// A device-only helper shared through #[tt_bare::kernel(module = "...")].
pub(super) fn invert<T: core::ops::Not<Output = T>>(x: T) -> T {
    !x
}
