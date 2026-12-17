# KeyBox Windows frame scheduling patch

Based on crates.io gpui-fast-windows 0.1.23, with upstream license files retained.

FrameRequest::request now always wakes the worker. Previously it assumed a pending request meant that a worker was still scheduled to consume it. The worker can skip a hidden startup window without consuming that request, then go back to sleep. All later invalidations see pending=true and fail to wake it. The window remains on its first frame until a native resize forces a paint.

FrameWake already coalesces wakeups through its pending boolean. The added unit test models the skipped request and checks that another request wakes the worker again.

The upstream native test module also requires serde_json as a dev dependency; it is declared here for the standalone workspace tests. Runtime dependencies are unchanged.
