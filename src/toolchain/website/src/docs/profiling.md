---
layout: page
video: profiler
permalink: /docs/profiling/
eleventyComputed:
  title: "{{ (video | video).name }}"
  description: "Find where an Osprey program spends its time with the CPU profiler in VS Code, and check a program for memory leaks with ARC."
tags: [profiling, video, profiler, vscode, memory]
---

Profiling shows where a program spends its time. The Osprey VS Code extension samples a running program, draws a flame graph, and marks the hottest lines in your source. Any Osprey program can be profiled while it runs, with no restart.

{% videoPlayer video %}

## Profile the open file

1. Install the compiler and the VS Code extension ([Install Osprey](/docs/installation/)).
2. Open an `.osp` file. In the **Osprey Debug** view, open **Processes** and choose **Run & Profile CPU (Current File)**.
3. While it runs, the status bar counts samples and names the hottest function so far.
4. Click the counter to stop. The results open: a flame graph, the hot functions and the hot lines. Each hot line in the editor shows its share of the samples.

## Profile a running program

Build with `--profile` so samples carry source lines, start the program, then press the flame on its row in **Processes**. Hover the row to see its CPU and memory.

```sh
git clone https://github.com/Nimblesite/osprey-examples
cd osprey-examples/src/osprey/examples/profiling
osprey busy.osp --compile --profile -o busy
./busy
```

## Check for memory leaks

Choose a memory backend when you build: `gc` (the default, a tracing collector), `arc` (reference counting, frees a value when its last owner drops it) or `ownership` (moves and borrows checked at compile time). Osprey values never change once built, so they cannot form reference cycles.

Build with ARC and set `OSPREY_ARC_DEBUG=1`. When the program exits, it reports the objects still alive:

```sh
osprey words.osp --compile --memory=arc -o words
OSPREY_ARC_DEBUG=1 ./words
```

```text
[osp-arc] exit: 0 live objects, 0 KiB (+0 immortal)
[osp-arc] peak_live_bytes=1588894
```

`OSPREY_ARC_DEBUG=2` also lists each live object by kind. The profiler does not track the heap yet.

Both programs are in [`src/osprey/examples/profiling`](https://github.com/Nimblesite/osprey-examples/tree/main/src/osprey/examples/profiling).

## Transcript

{% videoTranscript video %}
