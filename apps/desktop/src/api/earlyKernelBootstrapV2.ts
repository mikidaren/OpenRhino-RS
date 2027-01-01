import {startEarlyKernelWarmupV2} from "./earlyKernelWarmupV2";

// An independent async module can download and initialize Rust alongside the
// application bundle. Only the workspace may open a document.
startEarlyKernelWarmupV2();