// The entry of the runtime module `wasm32-direct` joins with a program
// [WASM-TARGET-DIRECT-JOIN]. wasi-libc's `_start` calls `__main_void`; the
// joined `_start` points `osprey_direct_entry` at the program's `main` first.
int (*osprey_direct_entry)(void);

int __main_void(void);

int __main_void(void) {
    return osprey_direct_entry();
}
