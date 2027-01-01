# Assembler tools in LLM dialogs

Proposed on 30 December 2026, and revised on the same day. Revised again on 31 December 2026, after [the common interface for tool servers](spec-tool-servers.md) was built and the service was reviewed. Not built. **The tools themselves are now described in [the service's repository](https://github.com/davidbarkhuizen/debug-sandbox-service/blob/main/docs/tools.md).** This document has what yoke does, and why the tools differ from the dialog they came from.

The source is a dialog of 29 December 2026 between the owner and a language model. The owner asked for two things in it: a comprehensive list of the tools that a model would need to read, debug and write a full assembler program, and a signature for each. The list and the signatures are the model's proposals.

**What the owner has decided since,** on 30 December 2026, marked **[O]** below:

- **The tools stay as fine as in the dialog.** A competent model needs that control. Fewer and coarser tools would be wasteful
- **A live debugger session is essential**
- **Models may run programs,** which earlier decisions had ruled out
- **Building, running and debugging belong to a service of its own**, `debug-sandbox-service`, with an HTTP interface, in a repository of its own. It may be an MCP server as well. **In practice it will run on another machine in the network,** so that it can be isolated further. [Its specification](https://github.com/davidbarkhuizen/debug-sandbox-service/blob/main/docs/spec.md) follows from the needs of this document, made more general. It is developed there
- **Asking once** for each dialog, and not before each run; a harder sandbox; the GNU assembler first; profiling later
- **Both documents are approved in general.** Nothing is built yet
- **On 31 December 2026:** the service has only the common interface; includes are named one by one; in yolo mode, programs run without a question; the service's machine gets Ubuntu 26.04. `runs`, yoke's side of the question about programs, is on hold

Everything else is a proposal.

**Where something comes from**

| Mark | Meaning |
|---|---|
| **[D]** | As in the dialog |
| **[C]** | In the dialog, but changed here. The reason is beside it |
| **[N]** | New here. The dialog has nothing about it |
| **[O]** | Decided by the owner |

**How a claim is known:** **[V]** was read in yoke's code, at `3449038`. **[H]** was read in the help text of the program, on one x86-64 machine with Ubuntu. **[T]** was tried there. **[A]** is assumed. No assembler or linker was run on any file for this document. GDB and `strace` were tried on a system program, in a sandbox. All examples are made up to show the form.

## 1. Summary

With [tools](archive/spec-llm-tools.md), a model can read a workspace, and with [edits](archive/spec-llm-edits.md) propose changes to it. It cannot find out whether the assembler code that it wrote works. These tools let it assemble, link, run and step through a program.

```
 model ◄── tools ──► yoke ◄── common interface ─► the service ──► sandbox: as, ld, gdb, the program
                      │
                      └─ asks the user, reads the workspace, shows what happens
```

| Part | Does |
|---|---|
| **yoke** | Offers the tools to the model, as the service describes them; asks the user; takes sources from the workspace, with unsaved text, by the rules of the tools for reading; shows calls and results. **It has no code for this service** (SRV-1) |
| **The service** | Describes its tools; holds build folders and live sessions; builds, runs and debugs in a sandbox; keeps the limits |

Six points shape the design:

1. **This reverses earlier decisions.** The tools specification says "Nothing can be run", the edits specification decided against running, and v0.1 puts a debugger and linters out of scope. The owner has agreed to that, for programs in the service's sandbox. [The specification](spec.md) changes when this is built ([section 17](#17-changes-to-other-documents)).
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
| 32-bit x86 and ARM programs | The service begins with x86-64. The signatures keep `x86` and `arm64`, and answer that they are not supported yet |
| Windows programs: `execute_binary_windows`, `windows_amd64`, `runtime: 'windows'` | yoke supports Linux only |
| RISC-V, MIPS and others | The dialog names RISC-V in its notes, but no signature accepts it |
| Attaching to a running process | [Section 5](#5-what-differs-from-the-dialog-and-why) |
| Docker | Section 6.6 |
| Tools for Rust, C++ and other languages | The service is made so that it can have them. The tools for them would be another specification |

## 3. Requirements

| ID | Requirement |
|---|---|
| TOOL-18 | A model can assemble, link, run and debug a program, if the user has allowed programs in that dialog. They are not allowed unless `llm.toml` says so |
| TOOL-19 | No program that a model built runs in a dialog before the user has agreed to that there, unless [yolo mode](archive/spec-llm-approval.md) is on (APPR-3). One answer holds until the tab closes, and can be taken back |
| TOOL-20 | yoke starts no program for a model. Everything runs in the service, in its sandbox: without network, and without the user's files and environment. Without the service, these tools say so, and the rest goes on working |
| TOOL-21 | Time, memory, processes, files and output are limited by the service. When a limit is reached, the model is told which one it was |
| TOOL-22 | What is built sees only sources that the tools for reading can reach, as they are in the editor |
| TOOL-23 | Nothing is written to the workspace. What is built stays in a build folder of the service, which is deleted when the tab closes |
| TOOL-24 | `Esc` ends a program that is running at once. It stops a debugger's program where it is, and the session stays. Closing the tab and quitting end all of it |
| TOOL-25 | A result says what happened, in a form that is the same each time. If something was cut off, it says so |
| TOOL-26 | If an external program is missing, the model is told its name, and the rest goes on working. yoke installs nothing |
| TOOL-27 | A debugger session keeps its state between calls, and between questions of the dialog |
| TOOL-28 | A step of the debugger is never made twice because an answer was lost |

TOOL-3 stays as it is: with `ask`, results are sent only after the user agrees. LLM-4, LLM-11 and TOOL-5 to TOOL-10 apply to these tools too.

## 4. The tools at a glance

Their arguments, results and errors are in [the service's document](https://github.com/davidbarkhuizen/debug-sandbox-service/blob/main/docs/tools.md).

| Tool in the dialog | Here |
|---|---|
| `assemble_with_gas`, `assemble_with_nasm`, `compile_c_source_with_cc` | Kept |
| `link_binary_with_ld` | Kept. Uses `cc` for programs with the C library |
| `disassemble_with_objdump`, `read_elf_header` | Kept |
| `execute_binary` (`execute_binary_linux`), `monitor_system_calls` | Kept |
| `launch_gdb_session` | Kept, for programs only |
| `inspect_registers_state`, `dump_memory_region`, `step_instruction` (`step_instruction_assembly`) | Kept |
| `continue_execution` | **[N]** Without it a breakpoint cannot be reached |
| `run_gdb_command` | **[N]** Breakpoints, the call stack, changing a register, and all else that has no tool |
| `close_gdb_session` | **[N]** Without it a session cannot be ended |
| `run_perf_events`, `check_valgrind_output` | Later |
| `check_linter_rules`, `abi_compliance_checker`, `simulate_cache_behavior` | Later, if at all: they are not defined well enough ([section 6](#6-tools-for-later-and-one-that-is-replaced)) |
| `run_in_docker_container` | Replaced by the service's sandbox |

These 15 tools are a [toolbox](archive/spec-llm-toolboxes.md), `assembler`. A model gets them only if the user opened the box for the workspace or the dialog, or if the model opened it because it needed it. The tools specification warns that many tools make a small model choose badly. The owner's answer is that the tools are made for a competent one. [Section 13](#13-trying-it-first) measures both, and a model that cannot use them does not have to be given them, as they are off at first.

## 5. What differs from the dialog, and why

**For all tools**

- **Names in place of paths.** The dialog has full paths such as `/tmp/code.o`, and says that paths should be restricted. A name in the build folder does that.
- **Addresses are text.** The dialog has numbers. JSON numbers are often read as floating point, which is not exact above 2^53, and debuggers show hexadecimal.
- **`source_code` or `source_path`, for all three that build.** The dialog gives the assemblers only the first and the C compiler only the second. Sending a whole source for each try costs many tokens, and a copy in a call is not the file that the user sees and that `edit_file` changes.
- **`include_files` in place of `include_paths`.** The common interface knows files, and not folders. The price: a model has to list them.
- **What a program did is a result, and no error.** The dialog has a crash and a mistake in a source as errors. But the model wants to look at them, and output of a program is not text by the service.
- **Warnings are returned.** The dialog drops them, and they often point at the mistake.

**For single ones**

| Tool | Difference | Why |
|---|---|---|
| The assemblers | `flags` may not set format, output or folders | The dialog's example `["-f", "elf64"]` can contradict `architecture` |
| `assemble_with_gas` | `syntax_style` only for `x86` and `x64`; `flags` are for `as` | It means nothing for ARM. The dialog's example `-c` is one for `gcc` |
| `compile_c_source_with_cc` | No `libraries` | Nothing is linked here |
| `link_binary_with_ld` | No `library_paths`. `cc` links programs with the C library, always with `-no-pie` | Other folders do not exist in the sandbox. The start files are needed. Addresses in the file and in the debugger then agree |
| `execute_binary` | `signal`, `stdin` | The dialog has no place for a crash, which is the case that matters most |
| `disassemble_with_objdump` | The range is one of addresses | `objdump` takes addresses, and so do the other tools |
| `read_elf_header` | A symbol can have the type `none` | Labels in assembler code often have none |
| `monitor_system_calls` | No `output_format` | `strace` has no JSON, and a reader for its lines is much work for little |
| `launch_gdb_session` | No `running_process`, `process_id` or `target_type`. The program is started | Such a process is outside the sandbox: a model could read the memory of the browser, or of yoke with its key. Registers exist only once a program runs |
| `step_instruction` | `stepi` is one instruction, also into a function. No `break_on_next`. `count`, `report_registers`, `report_memory` | The dialog explains `stepi` wrongly, and `break_on_next` changes nothing. The others save requests to the model and take no control away |
| `dump_memory_region` | Lines in hexadecimal | A list of numbers takes more tokens, and the model would have to count |

**One session for each dialog** at first. **It stays between questions** [O]: the user can read a reply, ask something, and the program still stands where it was.

**A step sees the text from before its own edits,** as today. So a change and the assembling of its result need two steps. The trial ([section 13](#13-trying-it-first)) shows whether models have to be told.

## 6. Tools for later, and one that is replaced

"Req." says whether an argument is required.

### 6.1 `run_perf_events`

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

### 6.2 `check_valgrind_output`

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

### 6.3 `check_linter_rules`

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

### 6.4 `abi_compliance_checker`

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

### 6.5 `simulate_cache_behavior`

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

### 6.6 Replaced: `run_in_docker_container`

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

- **Calls of a step run in order, one at a time, and see what the earlier ones built.** If one fails, the next ones find no file, and say so.
- A model can stay with `source_code` and never touch the workspace. The user then takes the source from the reply.
- The dialog's workflow begins with `generate_assembly`, which it never defines. No tool is needed: the model writes the text itself.
- Its workflow checks the ABI before anything is assembled, but `abi_compliance_checker` needs a compiled file.
- **20 steps for one question is too few for a debugger** that goes one instruction at a time. The user can set more with `max-steps` in `llm.toml`, or no limit (TOOL-79). Whether 100 is enough has to be tested ([section 13](#13-trying-it-first)). `Esc` works as before, and the header shows the count. The other limits of the tools specification stay, also that on the size of what is sent.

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
| A model runs programs without the user knowing | The question, the header and the rows. In yolo mode, only the last two | yoke |
| Others use the service, or listen on the way | A secret, a check of who listens on the port, SSH with certificates between two machines, no requests from web pages ([its section 9](https://github.com/davidbarkhuizen/debug-sandbox-service/blob/main/docs/spec.md#9-where-it-runs-and-who-may-use-it)) | Both |

The rule of the tools specification holds: reading private files, reading hostile text and sending to any address must not come together. The program has no network. Results come back to yoke, and go to the model's server by the setting for tools.

### What yoke sends to the service

- **The source** of the call, or the file of `source_path`, as it is in the editor
- **The files of `include_files`,** each by the rules of `read_file`
- **With each file its path in the workspace,** as for all tool servers
- **Nothing else.** The service never learns where the workspace is, and has no key

**On another machine,** these sources leave the user's machine. They go through SSH, which the service's own command `connect` keeps up. yoke itself connects only to `127.0.0.1`. The file that `connect` writes has the name of the machine as `machine`, and the question to the user names it.

### Agreeing [O]

**The user is asked once in each dialog,** when a model first wants to run a program. The answer holds until the tab closes. A dialog that is opened again asks again.

*Why not before each run:* nobody can judge machine code in a prompt, so the user would learn to press the key without looking. The sandbox is what protects, and it is there each time.

**Every tool that the service marks with `runs` is asked for,** and one answer holds for all of them. These are the six that start or move a program. The ones that build or look at files are not asked for: they are known programs, in the sandbox, and the user has turned on the box.

**In yolo mode nobody asks** [O], as for everything else there (APPR-3). That is what it is for. The box still has to be turned on: yolo mode never offers one of a server that is off (TOOL-78). It is one more reason for a machine of its own.

```
   ▾ execute_binary seven
       built from source_code, 6 lines
 ──────────────────────────────────────────────────────────────
 Let this dialog run programs on sandbox-host?  [x] Allow  [r] Refuse  [Esc] Look first
```

- It comes before any call of the step runs. Refusing gives those that run a program `error: the user refused`, and the others go on. The next one asks again.
- It has another key than the questions about sending and changes, so that a habit does not answer it.
- **Allow or Stop LLM Programs** takes it back at any time. The context is then deleted, and with it all that runs. The model is told at its next call.
- The questions about sending and changes stay as they are. With `ask`, results of programs are sent only after the user agrees.

### Ending

| | |
|---|---|
| `Esc` | Stops the call that is running: a job ends, and the program of a session stands still where it is |
| Closing the tab, quitting, turning off tools, stopping programs, opening another workspace | Deletes the context: the build folder, and all that runs |
| yoke crashes | The service deletes the context when it has not been used for a time |
| The service ends, or is started anew | The next call says that files and session are gone, and does nothing. Sources are in the workspace or in the dialog, so nothing is lost |

## 9. The service

- **The user starts it,** as with Ollama. yoke does not start, install or update it.
- **Where it runs:** normally on another machine in the network, or on the user's own.
- **yoke finds it** as every tool server, by a file with its address and secret ([how](spec-tool-servers.md#3-finding-a-server)). For another machine, the service's command `connect` writes that file. yoke does not notice a difference, but for the name of the machine in it.
- **Architecture and tools** are those of the service's machine, which may differ from the user's.
- **What it needs** (`bwrap`, `as`, `ld`, `gdb`, `strace`, `cc`; `nasm` for NASM) is its own matter. If something is missing, `problems` tells the user. On the machine that was looked at, all of them were there but `nasm`.
- **A missing program does not change the list of tools,** which must stay the same for the server's cache. The call gives an error, and the row tells the user the same.

## 10. Settings, command and tab [N]

In `llm.toml`:

```toml
[toolboxes]
# off, offer (the model opens it when it needs it) or open. For single
# workspaces too: see the specification of toolboxes. This is the default.
assembler = "off"
```

There is no setting for the service itself.

- The box has an effect only if `tools` is `ask` or `on`. It does not need `edits`. An open box is no permission to run anything: the user is still asked once in each dialog, unless yolo mode is on.
- A dialog that is opened again has the setting it had, but asks again.

| Command | Default key | |
|---|---|---|
| Allow or Stop LLM Programs | | For this dialog. If tools are off: `turn on tools first`. Without a tool that runs programs: `no tool of this dialog runs programs` |

The header says `tools: ask, edits, [assembler]`. Rows are as for other tools. Many steps of a session in a row are one row that unfolds, such as `▸ 23 steps in sort`, so that the dialog stays readable.

## 11. Structure

**There is no code for this service in yoke.** What it needs is general, and belongs to [tool servers](spec-tool-servers.md):

| What | State |
|---|---|
| Finding a server, its tools and boxes, files in place of paths, long results | Built |
| `context`: a state for each dialog, repeating and stopping | Built, against a stand-in |
| `runs`: the question, its answer in the `Dialog`, the command to take it back, and `machine` | Built, against a stand-in |
| Many steps of a session in a row as one row | Open. The rows of other tools gain from it too |

- **No sandbox, no GDB and no process handling in yoke.** This is the main gain from the service.
- **The number of steps** is the setting `max-steps`, as for all tools.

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
      "report_memory": {"type": "string", "description": "Memory to return as well: an address or expression and a length, such as $rsp 32"},
      "first_character": {"type": "integer", "description": "Where to go on in a long result, which says so. Give the same other arguments again. Default: 1"}},
    "required": ["session_id", "mode"]}}}
```

## 12. Tests

**With a fake server** in CI, as for all tool servers. What is tested for `context` is in [their specification](spec-tool-servers.md). For `runs`:

- **Agreeing:** nothing runs before the answer, with `ask` and with `on`; one answer holds for all tools with `runs`; refusing; taking it back while something runs; a dialog that is opened again; yolo mode
- **Sources:** `source_path` and `include_files` with unsaved text; files that may not be read, also through links; the error does not reveal that a file exists
- **Ending:** `Esc`, closing the tab and quitting, in each state
- **A session across questions,** and across 100 steps

Arguments, limits and errors of the tools are tested in the service's repository.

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
| 1 | `context` | yoke | **Done** with 0.7.0 |
| 2 | The service, up to its step 6 | Its own repository | [Its section 14](https://github.com/davidbarkhuizen/debug-sandbox-service/blob/main/docs/spec.md#14-order-of-work) |
| 3 | `runs`: the question and the command | yoke | **Done** on 1 January 2027. Still open: many steps of a session in one row, and trying it with both model servers |
| 4 | The trial of section 13, with the tools for building and running, then with those for debugging | yoke | Section 13 is done |
| 5 | README, the other specifications, and the checks by hand | yoke | [checks.md](checks.md) has a row for each requirement |

Step 3 needed only a stand-in for the service, so it was done before step 2.

## 15. Open questions

**Decided by the owner on 30 December 2026:** models may run programs, the fine tools, the live session, the service of its own, asking once in each dialog, GNU first, profiling later. **On 31 December 2026:** only the common interface, includes by name, no question in yolo mode, Ubuntu 26.04 for the machine.

Open. The text above assumes the recommendations.

| | Question | Recommendation |
|---|---|---|
| 1 | Is the box off until the user changes it? | **Yes,** as with edits at their start |
| 2 | Is a shared kernel safe enough? | **On a machine of its own, yes,** which is the plan. On the user's own machine, only for programs that a model writes for its user |
| 3 | Which `max-steps` should the README advise for debugging? | **To be found out** by research and tests ([section 13](#13-trying-it-first)). 100 is only the value to begin with |
| 4 | Add `continue_execution`, `run_gdb_command` and `close_gdb_session`, which the dialog does not have? | **Yes.** Debugging does not work without the first. The second replaces a tool for each feature of GDB |
| 5 | `source_path` for assemblers, and `source_code` for C? | **Yes, both** |
| 6 | Link with `cc` if the C library is used, in a tool that is named after `ld`? | **Yes.** The description says so |
| 7 | May the tools look at programs that the workspace already has? The dialog wants to analyse existing code, but such files are mostly ignored by Git, and so out of reach | **Not at first.** Only what was built in the dialog |
| 8 | How does a finished program get into the workspace? | **The source, through `create_file` and `edit_file`.** Built files are not kept |
| 9 | Should the user be able to look into the session, or step by hand? | **Not at first.** The service would allow it, as a debugger in yoke that shares the session. That is a feature of its own |

The questions about the service itself are in [its section 16](https://github.com/davidbarkhuizen/debug-sandbox-service/blob/main/docs/spec.md#16-decisions-and-open-questions).

## 16. The dialog: contradictions and gaps

What was found, and where this document deals with it.

| In the dialog | Here |
|---|---|
| Names differ between list, signatures and notes: `execute_binary_linux`, `step_instruction_assembly`, `inspect_registers` | The names of the signatures count |
| Paths should be restricted, but `mount_points` takes any | 6.6 |
| A container has an id that nothing uses, and nothing ends it | 6.6 |
| `architecture` and `flags` can contradict each other | 5 |
| `syntax_style` is required for ARM too | 5 |
| Breakpoints are needed, but no tool sets one or runs to one | 4 |
| Whether a program under GDB has started | 5 |
| `stepi` and `nexti` are explained wrongly, and `break_on_next` changes nothing | 5 |
| A step reports the new state in the list, but not in the signature | 5 |
| A crash is an error without details, though debugging it is the purpose | 5 |
| `libraries` when only compiling | 5 |
| Who adds the start files of the C library | 5 |
| Offsets or addresses | 5 |
| Source lines beside the disassembly are wanted in the list, but not in the signature | Open. `objdump` can add line numbers (`-l`) [H] |
| 64-bit values as JSON numbers | 5 |
| Tools without rules, a method or a defined result | 6.3 to 6.5 |
| `generate_assembly` is used but not defined; the ABI is checked before there is a file | 7 |
| No limit but one default time; no word on size of output, memory or processes | The service, section 8 |
| Nothing about asking the user | 8 |
| Backtraces, watching a place in memory, and changing registers or memory are not mentioned | 4 |

## 17. Changes to other documents

[spec.md](spec.md), the README and the checks have the question about programs. When the rest is built:

- **[spec.md](spec.md):** a debugger, and linters if the linter is built, in "Out of scope"; a link to this document
- **README** and **[checks.md](checks.md):** the settings, the command, the service, and a row for each requirement
