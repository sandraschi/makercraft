# Bench instruments, DSP and bundled skills

The **Instruments** tab and pure-Rust bench DSP modules help you inspect waveforms, decode digital buses and keep reference procedures at hand.

## Pure-Rust bench DSP

Analyze real captures or demo captures completely offline in pure Rust:

- **Waveform measurement (`bench_measure_waveform`)**: frequency, duty cycle, peak-to-peak and timing metrics.
- **Protocol decoders**: decode **UART** (`bench_decode_uart`), **SPI** (`bench_decode_spi`) and **I2C** traces directly from capture files.
- **VCD export (`bench_export_vcd`)**: write standard Value Change Dump files for GTKWave or PulseView.

## Live probes vs. demo captures

- **Read-only hardware probes**: SCPI/USBTMC oscilloscope (`scope_idn`, `scope_usb`), DMM (`dmm_scpi`), function generator (`fgen_scpi`), sigrok/SUMP logic analyzer (`logic_usb`, `logic_capture`), and Bus Pirate (`bus_probe`, `bus_pins`).
- **Labelled demo captures**: `makercraft-mcp instrument-capture <source>` writes clearly labelled demo files for seven bench instruments (oscilloscope, logic analyzer, multimeter, function generator, spectrum analyzer, JTAG/SWD adapter and Bus Pirate). It does **not** drive outputs, halt a CPU or flash firmware.

## Bundled skills and AI Chat Dock (`Ctrl+J`)

MakerCraft ships 8 embedded `SKILL.md` guides: `workflow`, `klipper-printer`, `grbl-cnc`, `oscilloscope`, `logic-analyzer`, `bus-pirate`, `vienna-makerspaces` and `buying-guide`.

- Press `Ctrl+J` in the window to open the **AI Chat Dock** (connects to Ollama, LM Studio or any OpenAI-compatible local endpoint) with read-only tool calling grounded in these skills.
- Export skills into your IDE with `makercraft-mcp skills export --to .cursor/skills`.
