    .section .text.transfer_b,"ax",@progbits
    .align 2
    .globl transfer_b
    .type transfer_b, @function
transfer_b:
    li a0,1
    tail exact_gemm
    .size transfer_b, .-transfer_b
