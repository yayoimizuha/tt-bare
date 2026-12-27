    .section .text.sfpu_worker,"ax",@progbits
    .align 2
    .globl sfpu_worker
    .type sfpu_worker, @function
sfpu_worker:
    li a0,4
    tail exact_gemm
    .size sfpu_worker, .-sfpu_worker
