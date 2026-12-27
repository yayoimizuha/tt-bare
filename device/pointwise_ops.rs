// Mailbox codes shared by Rust on the host and the RV32 image.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Unary {
    Copy = 0,
    Neg = 1,
    Abs = 2,
    Relu = 3,
    Exp = 4,
    Log = 5,
    Sqrt = 6,
    Gelu = 7,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub enum Binary {
    Add = 16,
    Sub = 17,
    Mul = 18,
    Div = 19,
    Min = 20,
    Max = 21,
}
