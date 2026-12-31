# Assembler tools in LLM dialogs

Proposed on 30 December 2026, and revised on the same day. Not built. For v0.1. "Today" means the code at `3449038`.

The source is a dialog of 29 December 2026 between the owner and a language model. The owner asked for two things in it: a comprehensive list of the tools that a model would need to read, debug and write a full assembler program, and a signature for each. The list and the signatures are the model's proposals.

**What the owner has decided since,** on 30 December 2026, marked **[O]** below:

- **The tools stay as fine as in the dialog.** A competent model needs that control. Fewer and coarser tools would be wasteful
- **A live debugger session is essential**
- **Models may run programs,** which earlier decisions had ruled out
- **Building, running and debugging belong to a service of its own**, `debug-sandbox-service`, with an HTTP interface, in a repository of its own. It may be an MCP server as well. **In practice it will run on another machine in the network,** so that it can be isolated further. [Its specification](https://github.com/davidbarkhuizen/debug-sandbox-service/blob/main/docs/spec.md) follows from the needs of this document, made more general. It is developed there
- **Asking once** for each dialog, and not before each run; a harder sandbox; the GNU assembler first; profiling later
- **Both documents are approved in general.** Nothing is built yet

Everything else is a proposal.

**Where something comes from**

| Mark | Meaning |
|---|---|
| **[D]** | As in the dialog |
| **[C]** | In the dialog, but changed here. The reason is beside it |
| **[N]** | New here. The dialog has nothing about it |
| **[O]** | Decided by the owner |

**How a claim is known:** **[V]** was read in yoke's code. **[H]** was read in the help text of the program, on one x86-64 machine with Ubuntu. **[T]** was tried there. **[A]** is assumed. No assembler or linker was run on any file for this document. GDB and `strace` were tried on a system program, in a sandbox. All examples are made up to show the form.

## 1. Summary

With [tools](archive/spec-llm-tools.md), a model can read a workspace, and with [edits](archive/spec-llm-edits.md) propose changes to it. It cannot find out whether the assembler code that it wrote works. These tools let it assemble, link, run and step through a program.

```
 model ◄── tools ──► yoke ◄── HTTP, or by SSH ─► the service ──► sandbox: as, ld, gdb, the program
                      │
                      └─ asks the user, reads the workspace, shows what happens
```

| Part | Does |
|---|---|
| **yoke** | Offers the tools to the model; asks the user; takes sources from the workspace, with unsaved text, by the rules of the tools for reading; shows calls and results |
| **The service** | Holds build folders and live sessions; builds, runs and debugs in a sandbox; keeps the limits |

Six points shape the design:

1. **This reverses earlier decisions.** The tools specification says "Nothing can be run", the edits specification decided against running, and v0.1 puts a debugger and linters out of scope. The owner has agreed to that, for programs in the service's sandbox. The other documents change when this is built ([section 17](#17-changes-to-other-documents)).
2. **The sandbox is the protection, not the user's review.** Nobody can review machine code in a prompt. So a program must be harmless even if it is hostile.
3. **Assembling is not harmless either.** `.incbin` and `#include` can put any readable file into the output, and an error message can quote it.
4. **The model does not make the sandbox,** and neither does yoke. In the dialog, the model starts the container and says which folders it sees. Then the model decides what it is kept from.
5. **A session keeps its state between calls.** Running a script again from the start for each question would repeat work, and would lose a state that took long to reach or does not come twice. [O]
6. **The cost is in the model's turns, not in the debugger.** An action in a live session took 0.2 to 7 ms [T]. A request to a model takes seconds, and sends the dialog again. So the tools stay fine, and each answer says enough for the next decision: a step returns the next instruction and what changed, and can bring registers and memory with it.

## 2. Scope

**Included at first**

- Assembling with the GNU assembler and with NASM, compiling a C file that goes with it, linking, running, debugging, disassembling, and tracing system calls
- Linux on x86-64, and programs for x86-64

**Not included**

| What | Why |
|---|---|
| Measuring with `perf`, checking memory with Valgrind | Later [O]. `perf` is blocked for ordinary users on the machine that was looked at, and Valgrind is not installed there |
| 32-bit x86 and ARM programs | The service begins with x86-64. The signatures keep `x86` and `arm64`, and answer `error: architecture x86 is not supported yet` |
| Windows programs: `execute_binary_windows`, `windows_amd64`, `runtime: 'windows'` | yoke supports Linux only |
| RISC-V, MIPS and others | The dialog names RISC-V in its notes, but no signature accepts it |
| Attaching to a running process | Section 6, `launch_gdb_session` |
| Docker | Section 6.21 |
| Creating files in the workspace | Decided for a second version of [edits](archive/spec-llm-edits.md#12-decisions) |
| Tools for Rust, C++ and other languages | The service is made so that it can have them. The tools for them would be another specification |

## 3. Requirements

TOOL-17 is the last number in use [V].

| ID | Requirement |
|---|---|
| TOOL-18 | A model can assemble, link, run and debug a program, if the user has allowed programs in that dialog. They are not allowed unless `llm.toml` says so |
| TOOL-19 | No program that a model built runs in a dialog before the user has agreed to that there. One answer holds until the tab closes, and can be taken back |
| TOOL-20 | yoke starts no program for a model. Everything runs in the service, in its sandbox: without network, and without the user's files and environment. Without the service, these tools say so, and the rest goes on working |
| TOOL-21 | Time, memory, processes, files and output are limited by the service. When a limit is reached, the model is told which one it was |
| TOOL-22 | What is built sees only sources that the tools for reading can reach, as they are in the editor |
| TOOL-23 | Nothing is written to the workspace. What is built stays in a build folder of the service, which is deleted with the tab |
| TOOL-24 | `Esc` ends a program that is running at once. It stops a debugger's program where it is, and the session stays. Closing the tab and quitting end all of it |
| TOOL-25 | A result says what happened, in a form that is the same each time. If something was cut off, it says so |
| TOOL-26 | If an external program is missing, the model is told its name, and the rest goes on working. yoke installs nothing |
| TOOL-27 | A debugger session keeps its state between calls, and between questions of the dialog |
| TOOL-28 | A step of the debugger is never made twice because an answer was lost |

TOOL-3 stays as it is: with `ask`, results are sent only after the user agrees. LLM-4, LLM-11 and TOOL-5 to TOOL-10 apply to these tools too.

## 4. The tools at a glance

| Tool in the dialog | Part | Here | Request to the service |
|---|---|---|---|
| `assemble_with_gas` | 1 | Kept | Job `assemble` |
| `assemble_with_nasm` | 1 | Kept | Job `assemble` |
| `compile_c_source_with_cc` | 1 | Kept | Job `compile` |
| `link_binary_with_ld` | 1 | Kept. Uses `cc` for programs with the C library | Job `link` |
| `execute_binary` (`execute_binary_linux`) | 1 | Kept | Job `run` |
| `monitor_system_calls` | 1 | Kept | Job `run` with `trace` |
| `disassemble_with_objdump` | 1 | Kept | Job `disassemble` |
| `read_elf_header` | 1 | Kept | Job `headers` |
| `launch_gdb_session` | 2 | Kept, for programs only | `POST sessions` |
| `inspect_registers_state` | 2 | Kept | `GET registers` |
| `dump_memory_region` | 2 | Kept | `GET memory` |
| `step_instruction` (`step_instruction_assembly`) | 2 | Kept | `step` |
| `continue_execution` | 2 | **[N]** Without it a breakpoint cannot be reached | `continue` |
| `run_gdb_command` | 2 | **[N]** Breakpoints, the call stack, changing a register, and all else that has no tool | `command` |
| `close_gdb_session` | 2 | **[N]** Without it a session cannot be ended | `DELETE` |
| `run_perf_events` | Later | Kept, without hotspots | None yet |
| `check_valgrind_output` | Later | Kept | None yet |
| `check_linter_rules` | Later | Nothing says what its rules are | |
| `abi_compliance_checker` | Later | Nothing says how it checks | |
| `simulate_cache_behavior` | Later | One of its results is not defined | |
| `run_in_docker_container` | None | Replaced by the service's sandbox | |

These 15 tools are a [toolbox](archive/spec-llm-toolboxes.md), `assembler`. A model gets them only if the user opened the box for the workspace or the dialog, or if the model opened it because it needed it. The tools specification warns that many tools make a small model choose badly. The owner's answer is that the tools are made for a competent one. [Section 13](#13-trying-it-first) measures both, and a model that cannot use them does not have to be given them, as they are off at first.

The parts are the order of work ([section 14](#14-order-of-work)). They are **[N]**.

## 5. Rules for all tools

### Arguments

They are checked as today: a missing, unknown or wrong argument gives an error, `null` counts as missing, and `"3"` is taken as 3 [V]. New kinds:

| Kind | Rule |
|---|---|
| One of several words | Exactly as written. Otherwise `error: architecture must be x86 or x64, not "amd64"` |
| A list of texts | At most 32, each at most 1,000 characters |
| Names and values, as in `environment_vars` | The same limits |
| An address | Text such as `"0x401000"`. A decimal number is accepted. **[C]** The dialog has numbers. JSON numbers are often read as floating point, which is not exact above 2^53, and debuggers show hexadecimal |

### Sources

| Argument | Rule |
|---|---|
| `source_code` | At most 16,000 characters, as in `edit_file`. A longer source has to be a file |
| `source_path` | A file of the workspace, by the rules of `read_file`. Unsaved text counts |

**[N]** The dialog gives the assemblers only `source_code` and the C compiler only `source_path`. Here all three take either, but not both: `error: give source_code or source_path, not both`.

- *Why `source_path` for assemblers:* sending a whole source for each try costs many tokens. And a copy in a call is not the file that the user sees and that `edit_file` changes.
- *Why `source_code` for C:* a model cannot create the C file otherwise.

A step sees the text from before its own edits, as today. So a change and the assembling of its result need two steps. The descriptions say so.

### Files that are built

Each dialog has a **build folder** in the service. `output_file`, `input_objects`, `executable_path`, `binary_path` and `target_path` are names of files in it.

- A name has 1 to 100 letters, digits, `.`, `_` and `-`, and begins with a letter or digit. So it can be neither a path nor an option of a program.
- **[C]** The dialog has full paths such as `/tmp/code.o`, and says that paths should be restricted. A name alone does that.
- An existing file is replaced. A debugger that is using it keeps the old one, and the result says so: `session 1 still has the old sort`.
- The folder stays for later questions of the dialog. A dialog that is opened again starts with an empty one.

### Results

yoke's results are text, and errors begin with `error: ` [V]. The dialog's `Result<success, error>` becomes:

| Case | Result |
|---|---|
| Success | One JSON object, with the field names of the dialog |
| Failure | `error: CODE: details`, with the codes of the dialog where it has some |

- **Size.** 16,000 characters for a result, as today. If something is left out, the object has `note`, in words: `"note": "stdout: the first 8000 of 51200 characters"`. No other field is ever added without being named below.
- **Text** that is not UTF-8 has replacement characters, and `note` says so.
- **A program that ends with an error code is a success** of `execute_binary`: it ran. An assembler that ends with one is a failure, as in the dialog.
- **Errors can tell something.** Messages of assemblers quote sources, so errors with program output count as something found, and with `ask` are sent only if the user agrees. `Failure::tells` does this already [V].

**Errors of every tool.** They are not repeated below.

| Error | When |
|---|---|
| `error: PROGRAM_not_installed: PROGRAM is not on the machine of the service` | It is missing. The form is that of `perf_not_installed` and `valgrind_not_installed` in the dialog |
| `error: no_sandbox: programs cannot be run safely here` | The service has no working sandbox |
| `error: no_service: debug-sandbox-service does not answer` | It is not running, or yoke has no secret for it. The user sees what to do; the model is told not to try again |
| `error: the user refused` | As today |
| `error: session_busy: the program is still running` | For all tools of a session |
| `error: file_not_found: there is no NAME. Built so far: code.o, sort` | A name that is not in the build folder. `execute_binary` says `not_found` instead, as in the dialog |
| `error: there is no file src/x.asm in the workspace` | As for `read_file`. The model is not told why |
| `error: timeout: stopped after 30 seconds` | A time limit |
| `error: limit: more than 512 MB of memory` | Another limit that ended the program, if the service can tell |

## 6. The tools

"Req." says whether an argument is required.

### 6.1 `assemble_with_nasm`

Assembles a source into an object file with NASM.

| Argument | Type | Req. | Default and limits | |
|---|---|---|---|---|
| `source_code` | text | one of the two | Section 5 | [D] |
| `source_path` | text | one of the two | Section 5 | [N] |
| `architecture` | `x86`, `x64` | yes | | [D] |
| `output_file` | text | yes | Such as `code.o` | [C] a name |
| `include_paths` | list of text | no | None. Folders of the workspace | [N] section 8 |
| `flags` | list of text | no | None | [D] |

- The output format follows from `architecture`, and debug information is always asked for.
- `flags` may not contain `-f`, `-o` or `-I`: `error: flags may not set the output format, the output file or include folders: use the arguments`. **[C]** The dialog's example is `["-f", "elf64"]`, which can contradict `architecture`.

**Result:** `success`, always true [D]; `output_file` [N]; `warnings`, the text that NASM wrote, perhaps empty [N]. The dialog drops warnings, which often point at the mistake.

**Errors:** `error: assembler_failed: CODE`, then what NASM wrote. [C] The dialog has `error_code` and `stderr` as fields.

```json
{"source_code": "global _start\nsection .text\n_start:\n    mov edi, 7\n    mov eax, 60\n    syscall\n",
 "architecture": "x64", "output_file": "seven.o"}
```
```json
{"success": true, "output_file": "seven.o", "warnings": ""}
```

A failure:

```
error: assembler_failed: 1
source_code:4: error: invalid combination of opcode and operands
```

### 6.2 `assemble_with_gas`

The same, with the GNU assembler.

| Argument | Type | Req. | Default and limits | |
|---|---|---|---|---|
| `source_code`, `source_path`, `output_file`, `include_paths`, `flags` | | | As for NASM | |
| `architecture` | `x86`, `x64`, `arm64` | yes | | [D] |
| `syntax_style` | `intel`, `att` | for `x86` and `x64` | Not allowed for `arm64` | [C] the dialog requires it always, but it means nothing for ARM |

- `intel` means `-msyntax=intel -mnaked-reg` [H].
- `flags` go to `as`, not to `gcc`. **[C]** The dialog says "GCC/GAS flags" with `-c` as the example, which `as` does not list [H]. It may not contain `-o`, `-I`, `--32`, `--64` or `--x32`.

**Result and errors:** as for NASM.

```json
{"source_path": "src/seven.s", "architecture": "x64", "syntax_style": "intel", "output_file": "seven.o"}
```
```json
{"success": true, "output_file": "seven.o", "warnings": ""}
```

### 6.3 `compile_c_source_with_cc`

Compiles a C file that calls the assembler code, or is called by it. It makes an object file, and does not link.

| Argument | Type | Req. | Default and limits | |
|---|---|---|---|---|
| `source_path` | text | one of the two | Section 5 | [D] |
| `source_code` | text | one of the two | Section 5 | [N] |
| `include_paths` | list of text | no | None. Folders of the workspace | [D] |
| `libraries` | list of text | no | None | [D], but see below |
| `output_file` | text | yes | Such as `wrapper.o` | [C] a name |

- It is compiled without optimization, so that it is easy to follow in a debugger. The dialog names no options.
- **`libraries` does nothing here**, as nothing is linked. It is accepted, and `note` says `libraries are used by link_binary_with_ld`.

**Result:** as for NASM. **Errors:** `error: compiler_failed: CODE`, then what `cc` wrote.

```json
{"source_code": "int seven(void);\nint main(void) { return seven(); }\n", "output_file": "wrapper.o"}
```
```json
{"success": true, "output_file": "wrapper.o", "warnings": ""}
```

### 6.4 `link_binary_with_ld`

Links object files into a program.

| Argument | Type | Req. | Default and limits | |
|---|---|---|---|---|
| `input_objects` | list of text | yes | 1 to 32 names | [D] |
| `libraries` | list of text | no | None. Such as `["c", "m"]` | [D] |
| `entry_point` | text | no | `_start` | [D] |
| `output_file` | text | yes | Such as `seven` | [C] a name |

- **[C] `library_paths` is left out.** Other folders than those of the system do not exist in the sandbox.
- **Without `c` in `libraries`**, `ld` is used, with `-e` and `-l` [H].
- **With `c`**, `cc` is used. [C] A program that uses the C library also needs its start files and the dynamic linker. `ld` adds neither by itself [A], and the dialog does not say who does. The program then begins at `main`, and `entry_point` is refused: `error: entry_point cannot be used with the C library: define main`.

**Result:** as for NASM. **Errors:** `error: linker_failed: CODE`, then what the linker wrote.

```json
{"input_objects": ["seven.o"], "output_file": "seven"}
```
```json
{"success": true, "output_file": "seven", "warnings": ""}
```

### 6.5 `execute_binary`

Runs a program in the sandbox, until it ends. The list in the dialog has `execute_binary_linux` and `execute_binary_windows`; its signature has this one name for both.

| Argument | Type | Req. | Default and limits | |
|---|---|---|---|---|
| `executable_path` | text | yes | A name | [C] |
| `arguments` | list of text | no | None | [D] |
| `environment_vars` | names and values | no | None. The program gets nothing else | [D] |
| `timeout_seconds` | whole number | no | 30, from 1 to 120 | [D] the default; [N] the limit |
| `stdin` | text | no | Empty. At most 16,000 characters | [N] many programs read something |

**Result:** `exit_code`, `stdout`, `stderr` [D]; `signal`, such as `"SIGSEGV"`, or null [N]. When a signal ends the program, `exit_code` is null. The dialog has no place for this, though a crash is the case that matters most here.

**Errors:** `timeout`, `permission_denied`, `not_found` [D]. After `timeout` come the parts of `stdout` and `stderr` that had arrived, as the dialog's `details`.

```json
{"executable_path": "seven", "timeout_seconds": 5}
```
```json
{"exit_code": 7, "signal": null, "stdout": "", "stderr": ""}
```

### 6.6 `disassemble_with_objdump`

Shows the machine code of a file as assembler text.

| Argument | Type | Req. | Default and limits | |
|---|---|---|---|---|
| `binary_path` | text | yes | A name | [C] |
| `section` | text | no | All sections with code | [D] |
| `syntax_style` | `intel`, `att` | yes | | [D] |
| `range_start` | address | no | The start | [C] |
| `range_end` | address | no | The end. This address is not included [H] | [C] |

**[C]** The dialog calls the range "offset in bytes". `objdump` takes addresses (`--start-address`, `--stop-address`) [H], and so do the other tools. In an object file the two are usually the same.

A section with data, such as `.data`, is shown as bytes and not as instructions.

**Result:** `assembly_lines`, a list of text [D]. If it is cut, `note` gives the `range_start` for the rest.

**Errors:** `invalid_binary`, `section_not_found` [D].

```json
{"binary_path": "seven", "section": ".text", "syntax_style": "intel"}
```
```json
{"assembly_lines": ["0000000000401000 <_start>:",
  "  401000: bf 07 00 00 00  mov edi,0x7",
  "  401005: b8 3c 00 00 00  mov eax,0x3c",
  "  40100a: 0f 05           syscall"]}
```

### 6.7 `read_elf_header`

Shows how a file is made up.

| Argument | Type | Req. | | |
|---|---|---|---|---|
| `binary_path` | text | yes | A name | [C] |

**Result** [D]: `architecture`: `x86_64`, `arm64` or `i386`; `entry_point_address`; `sections`, each with `name`, `address`, `size`; `symbols`, each with `name`, `address`, `type`: `function` or `variable`.

- Addresses are text [C].
- **[C]** Labels in assembler code often have no type. They get `"type": "none"`. The dialog has only the two, so they would be wrong or missing.
- At most 300 symbols.

**Errors:** `not_elf_format`, `file_not_found` [D].

```json
{"binary_path": "seven"}
```
```json
{"architecture": "x86_64", "entry_point_address": "0x401000",
 "sections": [{"name": ".text", "address": "0x401000", "size": 12}],
 "symbols": [{"name": "_start", "address": "0x401000", "type": "none"}]}
```

### 6.8 `launch_gdb_session`

Starts a program under GDB, and stops it before its first instruction.

| Argument | Type | Req. | Default and limits | |
|---|---|---|---|---|
| `target_type` | `binary` | yes | | [C] |
| `target_path` | text | yes | A name | [C] |
| `startup_command` | text | no | None. GDB commands, one on each line, such as `set disassembly-flavor intel` or `break sort` | [D] |
| `arguments` | list of text | no | None | [N] the program could not get any otherwise |
| `stdin` | text | no | Empty | [N] |

- **[C] `running_process` and `process_id` are left out.** Such a process is outside the sandbox. A model could read the memory of the user's browser or of yoke, which holds the DeepSeek key. The service does not offer it. Many Linux systems forbid it anyway.
- **[C] The program is started.** The dialog says `attached` and does not say whether it runs. Registers and memory exist only once it does. GDB has `starti` for this [H].
- `startup_command` runs before the program starts. GDB can start a shell [H], but only inside the sandbox, where the model may run what it likes. So its commands are not checked.
- **One session for each dialog** at first. Another call ends the earlier one, and `note` says so. The service allows more.
- **The session stays between questions** [O]. The user can read a reply, ask something, and the program still stands where it was. The service ends it after 2 hours without a request, by default; the next call then gets `session_invalid`, and the model has to start again.

**Result:** `session_id`, `status`: `attached` [D]; `current_instruction_address`, `disassembly_line` [N], as for a step.

**Errors:** `error: launch_failed: ` and what GDB said. The dialog has a text without codes.

```json
{"target_type": "binary", "target_path": "seven", "startup_command": "set disassembly-flavor intel"}
```
```json
{"session_id": "1", "status": "attached",
 "current_instruction_address": "0x401000", "disassembly_line": "mov edi,0x7"}
```

### 6.9 `inspect_registers_state`

Shows registers of the stopped program. The dialog's notes also call it `inspect_registers`.

| Argument | Type | Req. | Default and limits | |
|---|---|---|---|---|
| `session_id` | text | yes | | [D] |
| `scope` | `all`, `general_purpose`, `control_flags` | yes | | [D] |
| `specific_registers` | list of text | no | None. Upper or lower case | [D] |

**[N]** If `specific_registers` is given, only those are returned, whatever `scope` says. The dialog does not say which counts.

**Result:** `registers`: names in lower case, and values as text [C]. The flags are also given by name.

**Errors:** `session_invalid`, `target_not_responding` [D]; `error: no register named foo` [N].

```json
{"session_id": "1", "scope": "general_purpose", "specific_registers": ["RDI", "RIP", "eflags"]}
```
```json
{"registers": {"rdi": "0x7", "rip": "0x401005", "eflags": "0x202 [ IF ]"}}
```

### 6.10 `dump_memory_region`

Reads memory of the stopped program.

| Argument | Type | Req. | Default and limits | |
|---|---|---|---|---|
| `session_id` | text | yes | | [D] |
| `start_address` | address | yes | | [C] text |
| `length_bytes` | whole number | yes | 1 to 1,024 | [D]; [N] the limit |

**Result:** `data`: the bytes in hexadecimal, 16 on a line, each line with its address. **[C]** The dialog has a list of numbers from 0 to 255. That takes more tokens, and the model would have to count to find an address.

**Errors:** `session_invalid` [N]; `invalid_address` [D], if no byte can be read. If only the first bytes can be, they are returned, and `note` says how many. **[C]** The dialog's `segfault` is left out: reading through a debugger does not cause one in the program.

```json
{"session_id": "1", "start_address": "0x401000", "length_bytes": 12}
```
```json
{"data": "0x401000: bf 07 00 00 00 b8 3c 00 00 00 0f 05"}
```

### 6.11 `step_instruction`

Goes on by one instruction, or by some. The list in the dialog calls it `step_instruction_assembly`; its signature has this shorter name.

| Argument | Type | Req. | Default and limits | |
|---|---|---|---|---|
| `session_id` | text | yes | | [D] |
| `mode` | `stepi`, `nexti` | yes | | [D] |
| `count` | whole number | no | 1, at most 100 | [N] |
| `report_registers` | list of text | no | None | [N] |
| `report_memory` | text | no | None. An address or expression, and a length: `$rsp 32` | [N] |

- **[C] The meaning of `mode`.** The dialog explains `stepi` as "same line if possible", which is wrong. `stepi` goes on by exactly one instruction, also into a function. `nexti` goes past calls of functions [H].
- **[C] `break_on_next` is left out.** A step always stops at the next instruction, so it would change nothing.
- **Why `count`.** For going through a loop. The default stays one.
- **Why `report_registers` and `report_memory`.** They bring in one answer what the model would ask for next, and save a request to it. They take no control away. `continue_execution` has them too.
- yoke sends the number of the last stop with each step (`after_stop`). If an answer was lost, it asks where the program is, and does not step again (TOOL-28).

**Result**

| Field | | |
|---|---|---|
| `status` | `stopped` | [D] |
| `current_instruction_address`, `disassembly_line` | Of the next instruction | [D] |
| `changed_registers` | Names and new values, without `rip` | [N] the list in the dialog says that a step reports "the new state", but its signature does not |
| `signal` | Such as `"SIGSEGV"`, or null | [C] below |
| `output` | What the program wrote since the last call | [N] |

**[C]** In the dialog, `segmentation_fault` is an error without details. But the program then still stands at the instruction that caused it, which is what the model wants to see. So it is a result, with `signal`, and registers and memory can be read.

**Errors:** `process_exited`, with the exit code [D]; `session_invalid` [N]; `timeout`, after 10 seconds [N].

```json
{"session_id": "1", "mode": "stepi"}
```
```json
{"status": "stopped", "current_instruction_address": "0x401005", "disassembly_line": "mov eax,0x3c",
 "changed_registers": {"rdi": "0x7"}, "signal": null, "output": ""}
```

### 6.12 `continue_execution` [N]

Lets the program go on until it stops. The dialog says that breakpoints are needed, and `startup_command` can set them, but no tool runs to one.

| Argument | Type | Req. | Default and limits |
|---|---|---|---|
| `session_id` | text | yes | |
| `until` | text | no | A name or an address, such as `sort` or `0x401005`. Stops there once |
| `timeout_seconds` | whole number | no | 30, from 1 to 120 |
| `report_registers`, `report_memory` | | no | As for `step_instruction` |

**Result:** the fields of `step_instruction`, and `reason`: `breakpoint`, `watchpoint`, `signal`, `timeout`. If the program has ended, `status` is `exited`, there is `exit_code`, and the address, the line and the registers are left out. The session is over then.

A time that is over is a result, with `reason: "timeout"`: the program is stopped where it is, and can be looked at.

**Errors:** `session_invalid`; `error: no place named foo`.

```json
{"session_id": "1"}
```
```json
{"status": "exited", "exit_code": 7, "signal": null, "output": ""}
```

### 6.13 `run_gdb_command` [N]

One command of GDB, as text. The dialog has `startup_command` for that, but only at the start. This keeps the list of tools from growing: breakpoints with conditions, watching a place in memory, the call stack, changing a register or memory, symbols.

| Argument | Type | Req. | Default and limits |
|---|---|---|---|
| `session_id` | text | yes | |
| `command` | text | yes | One line, at most 1,000 characters |

**Result:** `output`: what GDB said; and the fields of `step_instruction`, if the command moved the program.

**Errors:** `session_invalid`; `error: gdb: ` and what GDB said.

Commands are not checked by yoke: they run inside the sandbox, where the model may do what it likes.

```json
{"session_id": "1", "command": "break sort if $rcx > 3"}
```
```json
{"output": "Breakpoint 1 at 0x401020: file sort.s, line 9."}
```

### 6.14 `close_gdb_session` [N]

| Argument | Type | Req. |
|---|---|---|
| `session_id` | text | yes |

**Result:** `status`: `closed`. **Errors:** `session_invalid`.

```json
{"session_id": "1"}
```
```json
{"status": "closed"}
```

### 6.15 `monitor_system_calls`

Runs a program under `strace`, and lists its system calls.

| Argument | Type | Req. | Default and limits | |
|---|---|---|---|---|
| `binary_path` | text | yes | A name | [C] |
| `arguments` | list of text | no | None | [D] |
| `output_format` | `standard`, `json` | yes | | [D] |

It runs for at most 30 seconds. The dialog has the error `timeout`, but no time.

**Result** [D]: `syscalls` and `exit_code`. With `json`, `syscalls` is a list of objects with `time`, `name`, `args` and `ret`. With `standard`, it is a list of lines as `strace` writes them [N]: the dialog gives one result for both formats.

- `strace` does not offer JSON in its help [H], so the service reads its lines. It can give the names of arguments (`--arg-names`) [H]. If a line cannot be read, `args` has the whole of it as `text`.
- `time` is in seconds since the start, and `ret` is text, such as `"-1 ENOENT"` [C].
- `signal`, as for `execute_binary` [N].

**Errors:** `trace_failed`, `timeout` [D], the second with the calls so far.

```json
{"binary_path": "seven", "output_format": "json"}
```
```json
{"syscalls": [{"time": "0.000000", "name": "execve", "args": {"pathname": "/work/seven"}, "ret": "0"},
              {"time": "0.000310", "name": "exit", "args": {"status": "7"}, "ret": "?"}],
 "exit_code": 7, "signal": null}
```

### 6.16 Later: `run_perf_events`

Counts what the processor did, with `perf stat`.

| Argument | Type | Req. | Default and limits | |
|---|---|---|---|---|
| `binary_path` | text | yes | A name | [C] |
| `events` | list of text | no | `cycles`, `instructions`, `cache-misses`, `branch-misses` | [D]; [N] the default |
| `duration_seconds` | whole number | no | 10, from 1 to 60. Ends the program then | [D]; [N] the numbers |
| `arguments` | list of text | no | None | [N] as for `monitor_system_calls` |

**Result:** `summary`: names and counts [D]. An event that this processor does not have is null. **[C]** `per_instruction_hotspots`, which is optional in the dialog, is not returned: it needs a second run with `perf record`. `disassemble_with_objdump` and `step_instruction` help meanwhile.

**Errors:** `perf_not_installed`, `permission_denied` [D]. The second is likely: `kernel.perf_event_paranoid` was 4 on the machine that was looked at [T], which keeps ordinary users out [A]. yoke does not change it.

```json
{"binary_path": "seven", "events": ["cycles", "branches"]}
```
```json
{"summary": {"cycles": 101250, "branches": 9870}}
```

### 6.17 Later: `check_valgrind_output`

Runs a program under Valgrind, and lists errors in its use of memory.

| Argument | Type | Req. | Default and limits | |
|---|---|---|---|---|
| `binary_path` | text | yes | A name | [C] |
| `arguments` | list of text | no | None | [D] |
| `leak_check` | true or false | yes | | [D] |

It runs for at most 120 seconds [N], as Valgrind is slow. The dialog writes the option as `-leak-check=full`; it is `--leak-check=full` [A].

**Result** [D]: `valid_memory_access`; `leaks_reported`, how many; `error_summary`, each with `type`: `invalid_read`, `invalid_write` or `use_after_free`, and `location`. **[C]** `type` can also be `other`, as Valgrind finds more than these, such as jumps that depend on values that were never set.

Valgrind follows `malloc` and `free`. In a program without the C library it finds little [A]. The description says so.

**Errors:** `valgrind_not_installed` [D]; `timeout` [N].

```json
{"binary_path": "sort", "leak_check": true}
```
```json
{"valid_memory_access": false, "leaks_reported": 0,
 "error_summary": [{"type": "invalid_read", "location": "0x401032 in sort (sort.asm:18)"}]}
```

### 6.18 Later: `check_linter_rules`

As in the dialog, unchanged. It cannot be built from what is there.

| Argument | Type | Req. |
|---|---|---|
| `source_code` | text | yes |
| `architecture` | `x86`, `x64` | yes |
| `ruleset` | `standard`, `performance_heavy`, `security_focus` | yes |

**Result:** `warnings` and `errors`, each a list with `line` and `message`. **Errors:** a text.

**What is missing:** the rules of each set. The dialog names `asm-lint` as an example of a program. Whether it exists, and what it checks, was not looked up. `source_code` has no dialect, though NASM and GAS differ.

```json
{"source_code": "mov eax, 0\n", "architecture": "x64", "ruleset": "performance_heavy"}
```
```json
{"warnings": [{"line": 1, "message": "xor eax, eax is shorter"}], "errors": []}
```

### 6.19 Later: `abi_compliance_checker`

As in the dialog, except that `binary_path` would be a name.

| Argument | Type | Req. |
|---|---|---|
| `binary_path` | text | yes |
| `target_abi` | `sysv_amd64`, `windows_amd64`, `aapcs64_arm` | yes |
| `entry_point_function` | text | no |

**Result:** `compliant`; `violations`, each with `type`: `stack_alignment`, `register_preservation` or `calling_convention`, and `detail`. **Errors:** a text.

**What is missing:** how to check. The dialog names no program. Finding out from machine code alone whether every path keeps the stack aligned is not possible in general, so `compliant: true` would promise too much. A smaller check is possible: call the function under GDB, and compare the registers that it must keep, and the stack pointer, before and after. That proves something for one call only.

```json
{"binary_path": "sort.o", "target_abi": "sysv_amd64", "entry_point_function": "sort"}
```
```json
{"compliant": false, "violations": [{"type": "register_preservation", "detail": "rbx is changed and not restored"}]}
```

### 6.20 Later: `simulate_cache_behavior`

As in the dialog, which calls it "theoretical". It needs no external program and no sandbox.

| Argument | Type | Req. |
|---|---|---|
| `memory_access_pattern` | list of objects with `address` and `type`: `read` or `write` | yes |
| `cache_config` | object with `line_size_bytes`, `associativity`, `total_size_kb` | no |

**Result:** `hits`, `misses`, `evictions`, `locality_score`. **Errors:** `invalid_config`.

**What is missing:** the meaning of `locality_score`, which the dialog only calls "LRU/FIFO simulation score"; which of the two is used; the default of `cache_config`, for which it has the examples 64, 8 and 32; and where the pattern comes from. If the model writes the addresses itself, it measures its own guess.

```json
{"memory_access_pattern": [{"address": "0x1000", "type": "read"}, {"address": "0x1008", "type": "read"}],
 "cache_config": {"line_size_bytes": 64, "associativity": 8, "total_size_kb": 32}}
```
```json
{"hits": 1, "misses": 1, "evictions": 0, "locality_score": 0.5}
```

### 6.21 Replaced: `run_in_docker_container`

In the dialog: `image`, `mount_points` (`host_path`, `container_path`), `runtime` and `init_command`, with `container_id` and `status: 'running'` as the result, or an error as text. For example, `{"image": "ubuntu:22.04", "runtime": "linux"}` would return `{"container_id": "3f2a", "status": "running"}`.

**The model does not get this tool.** Its purpose, a separate and safe place to run in, is met by the service's sandbox, which is always there. The reasons:

- **`mount_points` lets the model choose any folder of the user's**, which undoes every rule about private files. It also contradicts the dialog's own note that access to the host must be prevented.
- **Images come from the network**, and so does what `init_command` installs in the dialog's example.
- **Access to Docker is about as good as being root** [A].
- **No other tool takes the `container_id`,** and none stops a container.

## 7. Working together

```
 write or change the source ─► assemble ─► link ─► run ─► right? ── yes ──► reply
        ▲                         │         │       │ no
        │                         ▼ errors  ▼       ▼
        └──────────────── look: disassemble, step, registers, memory, system calls
```

An example, after the workflow in the dialog. Each line is one step of the loop:

| | Calls | What the model learns |
|---|---|---|
| 1 | `read_file src/sort.asm` | The source |
| 2 | `assemble_with_nasm`, `link_binary_with_ld`, `execute_binary` | `signal: "SIGSEGV"` |
| 3 | `launch_gdb_session`, `continue_execution` with `report_registers` `rdi`, `rcx` | It stops at `mov eax,[rdi+rcx*4]`, and `rcx` is one too large |
| 4 | `launch_gdb_session` again, `run_gdb_command` `break sort.loop if $rcx > 2`, `continue_execution` | It stops just before the mistake |
| 5 | `step_instruction`, twice | The comparison lets one round too many through |
| 6 | `edit_file src/sort.asm` | The user agreed |
| 7 | As step 2 | `exit_code: 0`, and the right output |

- **Calls of a step run in order, and see what the earlier ones built.** If one fails, the next ones find no file, and say so.
- A model can stay with `source_code` and never touch the workspace. The user then takes the source from the reply.
- The dialog's workflow begins with `generate_assembly`, which it never defines. No tool is needed: the model writes the text itself.
- Its workflow checks the ABI before anything is assembled, but `abi_compliance_checker` needs a compiled file.
- **20 steps for one question is too few for a debugger** that goes one instruction at a time. While a session is open, a question may have 100 [N]. This number is a guess, and a setting until it has been tested ([section 13](#13-trying-it-first)). `Esc` works as before, and the header shows the count. The other limits of the tools specification stay, also that on the size of what is sent.

## 8. Safety

### Who does what

| Danger | What stands against it | Where |
|---|---|---|
| A program reads private files, such as keys | They do not exist in the sandbox | Service |
| A program sends something away | No network | Service |
| `.incbin` or `#include` of a private file | Building is in the sandbox too, and yoke sends only files that the tools may read | Both |
| It changes or deletes files, never ends, fills the memory | The sandbox and its limits | Service |
| It uses a defect of Linux to get out | **This remains.** The service makes it harder ([its section 8](https://github.com/davidbarkhuizen/debug-sandbox-service/blob/main/docs/spec.md#8-the-sandbox)), and on a machine of its own there is little to find | Service, and the one who sets it up |
| Its output misleads the model, or has control characters | The same as for files: results are not trusted, and are shown with visible symbols | yoke |
| A model runs programs without the user knowing | The question, the header and the rows | yoke |
| Others use the service, or listen on the way | A secret, SSH with certificates between two machines, no requests from web pages ([its section 9](https://github.com/davidbarkhuizen/debug-sandbox-service/blob/main/docs/spec.md#9-where-it-runs-and-who-may-use-it)) | Both |

The rule of the tools specification holds: reading private files, reading hostile text and sending to any address must not come together. The program has no network. Results come back to yoke, and go to the model's server by the setting for tools.

### What yoke sends to the service

- **The source** of the call, or the file of `source_path`, as it is in the editor
- **What it may include:** the files in its own folder and in `include_paths`, without the folders below them, that `reach` allows. At most 300 files and 10 MB
- **Nothing else.** The service never learns where the workspace is, and has no key

**On another machine,** these sources leave the user's machine. They go through SSH, which the service's own command `connect` keeps up. yoke itself connects only to `127.0.0.1`. The file that `connect` writes has the name of the machine, and the question to the user names it.

### Agreeing [O]

**The user is asked once in each dialog,** when a model first wants to run a program. The answer holds until the tab closes. A dialog that is opened again asks again.

*Why not before each run:* nobody can judge machine code in a prompt, so the user would learn to press the key without looking. The sandbox is what protects, and it is there each time.

| Call | |
|---|---|
| Assemble, compile, link, disassemble, read the header | Not asked: known programs, in the sandbox, and the user has turned programs on |
| `execute_binary`, `monitor_system_calls`, `launch_gdb_session` | Asked, if there is no answer yet in this dialog |
| Other calls in a session | Not asked |

```
   ▾ execute_binary seven
       built from source_code, 6 lines
 ──────────────────────────────────────────────────────────────
 Let this dialog run programs on sandbox-host?  [x] Allow  [r] Refuse  [Esc] Look first
```

- It comes before any call of the step runs. Refusing gives those that run a program `error: the user refused`, and the others go on. The next one asks again.
- It has another key than the questions about sending and changes, so that a habit does not answer it.
- **Allow or Stop LLM Programs** takes it back at any time, and ends what is running.
- The questions about sending and changes stay as they are. With `ask`, results of programs are sent only after the user agrees.

### Ending

| | |
|---|---|
| `Esc` | Ends a job. Stops the program of a session where it is |
| Closing the tab, quitting, turning off tools, stopping programs, opening another workspace | Deletes the build folder, and with it all that runs |
| yoke crashes | The service deletes the build folder when it has not been used for a time |
| The service ends | The next call says `no_service` or `session_invalid`. Sources are in the workspace or in the dialog, so nothing is lost |

## 9. The service

- **The user starts it,** as with Ollama. yoke does not start, install or update it.
- **Where it runs:** normally on another machine in the network, or on the user's own.
- **yoke finds it** by a file with its address and secret. On the same machine, the service writes it at each start. For another machine, the service's command `connect` writes it to the same place. yoke does not notice a difference, but for the name of the machine in it. yoke refuses a file that others can read, never shows the secret, and never gives it to a model.
- **Architecture and tools** are those of the service's machine, which may differ from the user's.
- **What it needs** (`bwrap`, `as`, `ld`, `gdb`, `strace`, `cc`; `nasm` for NASM) is its own matter. `GET /v1/info` says what is there. On the machine that was looked at, all of them were there but `nasm`.
- **A missing program does not change the list of tools,** which must stay the same for the server's cache. The call gives the error of section 5, and the row tells the user the same.
- **Versions.** yoke needs `/v1`, and says so if the service is older or has none of the tools of part 2.

## 10. Settings, command and tab [N]

In `llm.toml`:

```toml
[toolboxes]
# off, offer (the model opens it when it needs it) or open. For single
# workspaces too: see the specification of toolboxes. This is the default.
assembler = "off"

[programs]
# How to reach the service: a file with its address and secret. This is the default,
# for a service on this machine, and on another one by `connect`.
# service = "$XDG_RUNTIME_DIR/debug-sandbox-service/service.json"
```

- The box has an effect only if `tools` is `ask` or `on`. It does not need `edits`. An open box is no permission to run anything: the user is still asked once in each dialog.
- An older yoke refuses an `llm.toml` with a setting that it does not know [V].
- A dialog that is opened again has the setting it had, but asks again.

| Command | Default key | |
|---|---|---|
| Allow or Stop LLM Programs | | For this dialog. If tools are off: `turn on tools first`. Without the service: `the service for programs is not running` |

The header says `tools: ask, edits, [assembler]`. While something runs, it says `building`, `running` or `debugging 14/100`. Rows are as for other tools. Many steps of a session in a row are one row that unfolds, such as `▸ 23 steps in sort`, so that the dialog stays readable.

## 11. Structure

| Where | Change |
|---|---|
| `yoke-llm` | None. Tools, calls and results are general already [V] |
| `yoke/src/tools.rs` | The box `assembler`. What is allowed is one value by then ([toolboxes](archive/spec-llm-toolboxes.md#7-how-it-is-built)). Kinds of arguments from section 5 |
| `yoke/src/tools/programs.rs` (new) | The tools: arguments, the sources to send, requests, and results in the form of section 6 |
| `yoke/src/tools/service.rs` (new) | The client: finding the service, the secret, waiting, `after_stop`, errors |
| `yoke/src/app/dialog/steps.rs` | The question, `Doing::Waiting` for it, the number of steps, and the words in the header |
| `yoke/src/app/dialog.rs` | The build folder, the session and the user's answer belong to the `Dialog`, and end with it |
| `yoke/src/dialogs.rs` | None beyond that for toolboxes. Calls and results fit as they are |
| `yoke/src/llm.rs`, `main.rs` | The settings of the service. `--boxes assembler` for `--ask` comes with toolboxes |
| `yoke/src/command.rs` | The command |

- **HTTP.** `yoke-llm` has `ureq` for the models' servers [V]. The client uses the same, so no new crate is expected. The size of the program is measured.
- **Threads.** `Workspace::run` works on a thread already, with a flag that cancels it [V]. A request waits for a short time only, and then looks at the flag.
- **No sandbox, no GDB and no process handling in yoke.** This is the main gain from the service.

A tool looks like this to the model, as the others do:

```json
{"type": "function", "function": {
  "name": "step_instruction",
  "description": "Go on by one or more machine instructions in a session of launch_gdb_session. Returns the next instruction and the registers that changed.",
  "parameters": {"type": "object",
    "properties": {
      "session_id": {"type": "string", "description": "From launch_gdb_session"},
      "mode": {"type": "string", "enum": ["stepi", "nexti"], "description": "nexti goes past calls of functions, stepi into them"},
      "count": {"type": "integer", "description": "1 to 100. Default: 1"},
      "report_registers": {"type": "array", "items": {"type": "string"}, "description": "Registers to return as well"},
      "report_memory": {"type": "string", "description": "Memory to return as well: an address or expression and a length, such as $rsp 32"}},
    "required": ["session_id", "mode"]}}}
```

## 12. Tests

**With a fake service** in CI, as there is a fake server for models: every argument, limit and error of sections 5 and 6; the exact requests; no service, a wrong secret, one that goes away in the middle; an answer that is lost after a step; a session that was ended.

- **Sources:** `source_path` with unsaved text; files that may not be read, through `include_paths` and links; the error does not reveal that a file exists
- **Address:** any but `127.0.0.1` is refused, and the secret is not sent to it
- **Connections** that break before, during and after a step
- **Agreeing:** nothing runs before the answer, with `ask` and with `on`; refusing; taking it back while something runs; a dialog that is opened again
- **Ending:** `Esc`, closing the tab and quitting, in each state. The build folder is deleted
- **A session across questions,** and across 100 steps

**With the real service,** not in CI at first: the example `seven`, and the loop of section 7. The sandbox and its limits are tested in the service's own repository.

By hand, in the tab, with both servers: the loop of section 7, refusing, looking first, and stopping in a session.

## 13. Trying it first

As for edits, `yoke --ask SERVER FOLDER --boxes assembler` comes first. It prints each call, and does not ask: the user chose the folder, and the sandbox holds.

At least 20 small tasks for each server: write a program with known output, repair one that does not assemble, one that crashes, one with a wrong result that shows only after many rounds of a loop. Recorded are the right results, the requests to the model, the wrong calls, the time, and the tokens, also those that the list of tools takes in each request.

**How many steps a question needs** is measured, as nobody can judge it beforehand:

- First, look up what limits others use for agents with debuggers, and how many steps they report
- Then run the debugging tasks with a limit of 300, and record for each: the steps up to the right answer, whether the model went in circles, the tokens, and the time. Once with `report_registers` and `count`, and once without
- The limit becomes what 95% of the solved tasks needed, with some room. It may differ between a local model and a large one, so it stays a setting of the server
- Count or cost? If long sessions fail by the size of what is sent before they reach the limit of steps, then that is the limit to work on

**The proposed limit for the result** is that of edits: 80% right. The same tasks are also tried with part 1 alone. This shows what the live session adds, and whether a small local model can use the fine tools. If it cannot, they stay for the models that can.

## 14. Order of work

| | What | Where | Done when |
|---|---|---|---|
| 0 | [Toolboxes](archive/spec-llm-toolboxes.md), up to step 3 of its order of work | yoke | [Its section 10](archive/spec-llm-toolboxes.md#10-order-of-work) |
| 1 | The service, up to its first release | Its own repository | [Its section 14](https://github.com/davidbarkhuizen/debug-sandbox-service/blob/main/docs/spec.md#14-order-of-work) |
| 2 | The client, part 1, in the box, with `--ask` | yoke | Section 13 is done for part 1 |
| 3 | Part 2 | yoke | Section 13 is done for both parts |
| 4 | The question, the settings, the command and the rows | yoke | TOOL-18 to TOOL-28, with both servers |
| 5 | README, the other specifications, and the checks by hand | yoke | [checks.md](checks.md) has a row for each requirement |

Steps 2 and 3 can begin against the fake service as soon as the interface of the real one is settled. The owner has approved both documents in general.

## 15. Open questions

**Decided by the owner on 30 December 2026:** models may run programs, the fine tools, the live session, the service of its own, asking once in each dialog, GNU first, profiling later.

Open. The text above assumes the recommendations.

| | Question | Recommendation |
|---|---|---|
| 1 | Is the box off until the user changes it? | **Yes,** as with edits at their start |
| 2 | Is a shared kernel safe enough? | **On a machine of its own, yes,** which is the plan. On the user's own machine, only for programs that a model writes for its user |
| 3 | How many steps may a question have while a session is open? | **To be found out** by research and tests ([section 13](#13-trying-it-first)). 100 is only the value to begin with |
| 4 | Add `continue_execution`, `run_gdb_command` and `close_gdb_session`, which the dialog does not have? | **Yes.** Debugging does not work without the first. The second replaces a tool for each feature of GDB |
| 5 | `source_path` for assemblers, and `source_code` for C? | **Yes, both** |
| 6 | Link with `cc` if the C library is used, in a tool that is named after `ld`? | **Yes.** The description says so |
| 7 | May the tools look at programs that the workspace already has? The dialog wants to analyse existing code, but such files are mostly ignored by Git, and so out of reach | **Not at first.** Only what was built in the dialog |
| 8 | How does a finished program get into the workspace? | **The source, through `edit_file`** or by the user's own hand. Creating files is planned for edits. Built files are not kept |
| 9 | Should the user be able to look into the session, or step by hand? | **Not at first.** The service would allow it, as a debugger in yoke that shares the session. That is a feature of its own |

The questions about the service itself are in [its section 16](https://github.com/davidbarkhuizen/debug-sandbox-service/blob/main/docs/spec.md#16-decisions-and-open-questions).

## 16. The dialog: contradictions and gaps

What was found, and where this document deals with it.

| In the dialog | Here |
|---|---|
| Names differ between list, signatures and notes: `execute_binary_linux`, `step_instruction_assembly`, `inspect_registers` | The names of the signatures count |
| Paths should be restricted, but `mount_points` takes any | 6.21 |
| A container has an id that nothing uses, and nothing ends it | 6.21 |
| `architecture` and `flags` can contradict each other | 6.1 |
| `syntax_style` is required for ARM too | 6.2 |
| Breakpoints are needed, but no tool sets one or runs to one | 6.12, 6.13 |
| Whether a program under GDB has started | 6.8 |
| `stepi` and `nexti` are explained wrongly, and `break_on_next` changes nothing | 6.11 |
| A step reports the new state in the list, but not in the signature | 6.11 |
| A crash is an error without details, though debugging it is the purpose | 6.5, 6.11 |
| `libraries` when only compiling | 6.3 |
| Who adds the start files of the C library | 6.4 |
| Offsets or addresses | 6.6 |
| Source lines beside the disassembly are wanted in the list, but not in the signature | Open. `objdump` can add line numbers (`-l`) [H] |
| 64-bit values as JSON numbers | 5 |
| Tools without rules, a method or a defined result | 6.18 to 6.20 |
| `generate_assembly` is used but not defined; the ABI is checked before there is a file | 7 |
| No limit but one default time; no word on size of output, memory or processes | The service, section 8 |
| Nothing about asking the user | 8 |
| Backtraces, watching a place in memory, and changing registers or memory are not mentioned | 6.13 |

## 17. Changes to other documents

None is made yet. If this is agreed:

- **[spec-llm-tools.md](archive/spec-llm-tools.md):** TOOL-1; "Not included" in section 1; "Nothing can be run" in section 5; the last paragraph of section 11
- **[spec-llm-edits.md](archive/spec-llm-edits.md):** "running programs" in section 1, and decision 4
- **[spec-llm-dialog.md](archive/spec-llm-dialog.md):** point 4 of section 1: "nothing in them is ever run"
- **[spec-v0.1.md](spec-v0.1.md):** a debugger and linters in "Out of scope"; "Language servers and linter integration" in section 10, if the linter is built; a link to this document
- **README** and **[checks.md](checks.md):** the settings, the command, the service, and a row for each requirement
