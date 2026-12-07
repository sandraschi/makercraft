# ESD Bench Instruments, Bundled Skills & Local AI Chat

MakerCraft's **Instruments** bay and embedded skills bring electronics debugging and domain knowledge directly into the desktop workbench.

## Supported Bench Instruments & Probes

- **Bus Pirate Protocol Bridge**: Real-time pin logic levels and pullup voltage monitoring (`Bus Pirate v4 @3.3V`).
- **SCPI / USBTMC & Logic Probes**: Oscilloscope (`scope_idn`, `scope_usb`), Digital Multimeter (`dmm_scpi`), Function Generator (`fgen_scpi`), and sigrok Logic Analyzer (`logic_capture`, `logic_usb`).
- **Demo Captures**: `makercraft-mcp instrument-capture` generates labelled capture files for all 7 bench sources (oscilloscope, logic analyzer, multimeter, function generator, spectrum analyzer, JTAG/SWD, Bus Pirate) without driving live outputs.

## 8 Bundled Skills & Local AI Chat (`Ctrl+J`)

- Ships 8 embedded `SKILL.md` guides (`workflow`, `klipper-printer`, `grbl-cnc`, `oscilloscope`, `logic-analyzer`, `bus-pirate`, `vienna-makerspaces`, `buying-guide`) served via MCP `skill://` resources, `makercraft_skill_read`, and `makercraft-mcp skills export`.
- In-app AI Chat Dock (`Ctrl+J`) connects to Ollama, LM Studio, or any OpenAI-compatible endpoint with read-only tool calling.
