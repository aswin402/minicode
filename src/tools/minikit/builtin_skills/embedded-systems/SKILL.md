---
name: "embedded-systems"
description: "Bare-metal & RTOS embedded systems engineering (Jeffallan/claude-skills embedded-systems): zero-heap static allocation, volatile/MMIO register discipline, minimal deterministic ISRs, DMA ring buffers, and watchdog/power safety."
category: "runtime"
kind: "reference"
globs: ["*.c", "*.h", "*.ld", "platformio.ini"]
triggers: ["embedded-systems", "embedded", "firmware", "microcontroller", "rtos", "freertos", "stm32", "esp32", "mmio", "isr", "dma", "no_std"]
always_apply: false
---

# Embedded Systems & Firmware Engineering (`Jeffallan/claude-skills`)

## Invariants
1. **Zero Unbounded Dynamic Allocation**: Eliminate runtime `malloc`/`free` (or `alloc` in Rust `no_std`) after startup; size ring buffers, pools, and state machines statically at compile time so memory usage is 100% deterministic with zero heap fragmentation.
2. **Hardware Register & Concurrency Safety**:
   - Access Memory-Mapped I/O (MMIO) registers strictly through `volatile` / typed HAL/PAC accessors (never plain struct pointers vulnerable to compiler reordering).
   - Keep Interrupt Service Routines (ISRs) microsecond-short: capture/ack hardware flags, enqueue into a lock-free SPSC ring buffer or notify an RTOS task, and defer heavy parsing/logging to thread context.
3. **Fixed-Width Types & Overflow Guards**: Use explicit fixed-width integers (`uint8_t`, `uint32_t`, `u16`, `u32`), handle tick-counter wrap-around via unsigned subtraction `(uint32_t)(now - start) >= timeout`, and prevent stack overflow by bounding call depth and avoiding large stack arrays.
4. **Hardware Fault Resilience**: Configure hardware watchdogs, validate external sensor/bus frames (CRC + bounds checks), and design clean brownout/recovery states.
