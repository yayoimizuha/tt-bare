    .section .text.transfer_a,"ax",@progbits
    .align 2
    .globl transfer_a
    .type transfer_a, @function
transfer_a:
    li a0,0
    tail exact_gemm
    .size transfer_a, .-transfer_a
