    .section .text.matrix_worker,"ax",@progbits
    .align 2
    .globl matrix_worker
    .type matrix_worker, @function
matrix_worker:
    li a0,3
    tail exact_gemm
    .size matrix_worker, .-matrix_worker
