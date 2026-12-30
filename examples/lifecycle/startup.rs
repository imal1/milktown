//! Run the real entry point under the lifecycle executable's bundle identity.
//! The driver puts only document paths on argv, just as a normal launch does.
include!("../../src/main.rs");

pub(super) fn run() {
    main();
}
