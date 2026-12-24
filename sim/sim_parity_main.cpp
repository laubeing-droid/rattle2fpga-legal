// sim/sim_parity_main.cpp
// High-speed Verilator C++ Parity, Chaotic Backpressure & Fault-Injection Harness (Steps 071-078)
#include "Vlegal_engine_core.h"
#include "verilated.h"
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <deque>
#include <fstream>
#include <iostream>
#include <string>
#include <chrono>

struct ExpectedOut {
    bool     is_fault;
    uint8_t  mod;
    uint16_t cid;
    uint64_t sur;
    uint64_t vec_idx;
};

static uint64_t splitmix64(uint64_t &state) {
    state += 0x9E3779B97F4A7C15ULL;
    uint64_t z = state;
    z = (z ^ (z >> 30)) * 0xBF58476D1CE4E5B9ULL;
    z = (z ^ (z >> 27)) * 0x94D049BB133111EBULL;
    return z ^ (z >> 31);
}

static uint8_t compute_parity8(bool in_jur, uint64_t amt, uint32_t dly, bool has_exm) {
    uint8_t b0 = (in_jur ? 1 : 0) | (has_exm ? 2 : 0);
    uint8_t af = (amt & 0xFF) ^ ((amt >> 8) & 0xFF) ^ ((amt >> 16) & 0xFF) ^ ((amt >> 24) & 0xFF) ^
                 ((amt >> 32) & 0xFF) ^ ((amt >> 40) & 0xFF) ^ ((amt >> 48) & 0xFF) ^ ((amt >> 56) & 0xFF);
    uint8_t df = (dly & 0xFF) ^ ((dly >> 8) & 0xFF) ^ ((dly >> 16) & 0xFF) ^ ((dly >> 24) & 0xFF);
    return static_cast<uint8_t>(b0 ^ af ^ df ^ 0xA5);
}

int main(int argc, char **argv) {
    Verilated::commandArgs(argc, argv);

    std::string vec_file;
    uint64_t seed = 10001;
    int latency_k = 2;
    bool chaos_mode = true;

    for (int i = 1; i < argc; ++i) {
        if (std::strcmp(argv[i], "--vectors") == 0 && i + 1 < argc) vec_file = argv[++i];
        else if (std::strcmp(argv[i], "--seed") == 0 && i + 1 < argc) seed = std::strtoull(argv[++i], nullptr, 10);
        else if (std::strcmp(argv[i], "--latency") == 0 && i + 1 < argc) latency_k = std::atoi(argv[++i]);
        else if (std::strcmp(argv[i], "--no-chaos") == 0) chaos_mode = false;
    }

    if (vec_file.empty()) {
        std::cerr << "Usage: sim_parity --vectors <file> [--seed N] [--latency K] [--no-chaos]\n";
        return 2;
    }

    std::ifstream in(vec_file);
    if (!in) {
        std::cerr << "Failed to open vector file: " << vec_file << "\n";
        return 2;
    }

    struct VecRow {
        bool     in_jur;
        uint64_t amt;
        uint32_t dly;
        bool     has_exm;
        uint8_t  par8;
        uint8_t  exp_mod;
        uint16_t exp_cid;
        uint64_t exp_sur;
    };

    std::vector<VecRow> rows;
    rows.reserve(300000);
    unsigned int j_u, e_u, p_u, m_u, c_u;
    unsigned long long a_u, s_u;
    unsigned int d_u;
    std::string line;
    while (std::getline(in, line)) {
        if (line.empty()) continue;
        if (std::sscanf(line.c_str(), "%x %llx %x %x %x %x %x %llx",
                        &j_u, &a_u, &d_u, &e_u, &p_u, &m_u, &c_u, &s_u) == 8) {
            rows.push_back(VecRow{
                j_u != 0, static_cast<uint64_t>(a_u), static_cast<uint32_t>(d_u),
                e_u != 0, static_cast<uint8_t>(p_u), static_cast<uint8_t>(m_u),
                static_cast<uint16_t>(c_u), static_cast<uint64_t>(s_u)
            });
        }
    }

    auto *dut = new Vlegal_engine_core;
    auto tick = [&]() {
        dut->clk = 0;
        dut->eval();
        dut->clk = 1;
        dut->eval();
    };

    // Deterministic reset
    dut->rst = 1;
    dut->in_valid = 0;
    dut->out_ready = 1;
    dut->in_jurisdiction = 0;
    dut->amount_cents = 0;
    dut->delay_days = 0;
    dut->has_exemption = 0;
    dut->in_parity8 = 0;
    for (int i = 0; i < 4; ++i) tick();
    dut->rst = 0;

    uint64_t rng = seed ^ 0x55AA123456789ABCULL;
    std::deque<ExpectedOut> fifo;

    uint64_t sent = 0;
    uint64_t checked = 0;
    uint64_t faults_injected = 0;
    uint64_t faults_caught = 0;
    uint64_t stall_cycles = 0;
    uint64_t total_cycles = 0;
    uint64_t mismatches = 0;

    auto t0 = std::chrono::steady_clock::now();

    size_t idx = 0;
    int drain_extra = 0;

    while (idx < rows.size() || !fifo.empty() || drain_extra < latency_k + 4) {
        // Chaotic out_ready backpressure pattern (burst full-speed, pulse stalls, long stalls)
        bool next_out_ready = true;
        if (chaos_mode) {
            uint64_t r = splitmix64(rng);
            uint64_t phase = (total_cycles / 256) % 4;
            if (phase == 0) next_out_ready = true;                  // full-rate burst
            else if (phase == 1) next_out_ready = (r & 3) != 0;     // 25% random stall
            else if (phase == 2) next_out_ready = (r & 1) != 0;     // 50% pulse backpressure
            else next_out_ready = (total_cycles % 5 == 0);          // heavy 80% backpressure
        }
        dut->out_ready = next_out_ready ? 1 : 0;

        // Evaluate combinational in_ready before driving inputs
        dut->clk = 0;
        dut->eval();

        bool can_send = (dut->in_ready != 0);
        if (!can_send) stall_cycles++;

        // Decide whether to drive valid beat, fault-injected beat, or idle garbage beat
        bool send_idle = chaos_mode && ((splitmix64(rng) & 7) == 0);
        if (idx < rows.size() && !send_idle) {
            const auto &row = rows[idx];
            bool inject_parity_fault = (idx % 997 == 13);
            bool inject_domain_fault = (idx % 1999 == 29);

            dut->in_valid = 1;
            dut->in_jurisdiction = row.in_jur ? 1 : 0;
            dut->amount_cents = inject_domain_fault ? (1000000000000000ULL + 12345ULL) : row.amt;
            dut->delay_days = row.dly;
            dut->has_exemption = row.has_exm ? 1 : 0;
            uint8_t par = compute_parity8(row.in_jur, dut->amount_cents, row.dly, row.has_exm);
            dut->in_parity8 = inject_parity_fault ? static_cast<uint8_t>(par ^ 0x11) : par;

            if (can_send) {
                if (inject_parity_fault || inject_domain_fault) {
                    fifo.push_back(ExpectedOut{true, 0, 0, 0, idx});
                    faults_injected++;
                } else {
                    fifo.push_back(ExpectedOut{false, row.exp_mod, row.exp_cid, row.exp_sur, idx});
                }
                idx++;
                sent++;
            }
        } else {
            // Idle beat with deliberate random garbage payload to verify X/idle isolation (Step 069)
            dut->in_valid = 0;
            dut->in_jurisdiction = splitmix64(rng) & 1;
            dut->amount_cents = splitmix64(rng);
            dut->delay_days = static_cast<uint32_t>(splitmix64(rng));
            dut->has_exemption = splitmix64(rng) & 1;
            dut->in_parity8 = static_cast<uint8_t>(splitmix64(rng));
            if (idx >= rows.size() && fifo.empty()) drain_extra++;
        }

        // Capture output handshake BEFORE posedge updates state
        dut->eval();
        bool out_fire = (dut->out_valid || dut->hw_fault_out) && (dut->out_ready != 0);
        if (out_fire) {
            if (fifo.empty()) {
                std::cerr << "[FAIL] Spurious output beat at cycle " << total_cycles << "\n";
                mismatches++;
                break;
            }
            ExpectedOut exp = fifo.front();
            fifo.pop_front();

            if (exp.is_fault) {
                if (!dut->hw_fault_out || dut->out_valid ||
                    dut->modality_code != 0 || dut->clause_id != 0 || dut->penalty_surcharge_cents != 0) {
                    std::cerr << "[FAIL] Fault fail-safe mismatch at vec=" << exp.vec_idx
                              << " hw_fault=" << (int)dut->hw_fault_out
                              << " out_valid=" << (int)dut->out_valid << "\n";
                    mismatches++;
                    break;
                }
                faults_caught++;
            } else {
                if (!dut->out_valid || dut->hw_fault_out ||
                    dut->modality_code != exp.mod ||
                    dut->clause_id != exp.cid ||
                    dut->penalty_surcharge_cents != exp.sur) {
                    std::cerr << "[FAIL] Parity mismatch at vec=" << exp.vec_idx
                              << " expected(mod=" << (int)exp.mod << ",cid=" << exp.cid
                              << ",sur=" << exp.sur << ") got(mod=" << (int)dut->modality_code
                              << ",cid=" << dut->clause_id << ",sur=" << dut->penalty_surcharge_cents << ")\n";
                    mismatches++;
                    break;
                }
            }
            checked++;
        }

        // Rising clock edge
        dut->clk = 1;
        dut->eval();
        total_cycles++;
    }

    auto t1 = std::chrono::steady_clock::now();
    double secs = std::chrono::duration<double>(t1 - t0).count();
    double mcps = (static_cast<double>(total_cycles) / secs) / 1e6;

    std::printf(
        "[SHARD seed=%llu] checked=%llu (faults=%llu/%llu) cycles=%llu stalls=%llu elapsed=%.3fs rate=%.2f Mcps mismatches=%llu\n",
        (unsigned long long)seed,
        (unsigned long long)checked,
        (unsigned long long)faults_caught,
        (unsigned long long)faults_injected,
        (unsigned long long)total_cycles,
        (unsigned long long)stall_cycles,
        secs,
        mcps,
        (unsigned long long)mismatches
    );

#if VM_COVERAGE
    std::string cov_path = "sim/build/coverage_seed_" + std::to_string(seed) + ".dat";
    VerilatedCov::write(cov_path.c_str());
#endif

    delete dut;
    return (mismatches == 0 && checked == sent && faults_caught == faults_injected) ? 0 : 1;
}
