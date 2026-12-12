//! [FAILURE-EXPLICIT] A bound on nested callable invocation, so self-application
//! through a recursive type fails closed instead of overflowing the stack.
/// Nested invocations deeper than this are a knot, not a program: real
/// callback chains nest a few dozen deep at most.
pub(super) const INVOCATION_DEPTH: usize = 256;

std::thread_local! {
    static DEPTH: core::cell::Cell<usize> = const { core::cell::Cell::new(0) };
}

/// One level of nested invocation, released when dropped.
pub(super) struct InvocationDepth;

impl InvocationDepth {
    pub(super) fn enter() -> Option<Self> {
        DEPTH.with(|depth| {
            (depth.get() < INVOCATION_DEPTH).then(|| {
                depth.set(depth.get() + 1);
                Self
            })
        })
    }
}

impl Drop for InvocationDepth {
    fn drop(&mut self) {
        DEPTH.with(|depth| depth.set(depth.get() - 1));
    }
}
