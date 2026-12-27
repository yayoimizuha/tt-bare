    .section .text.transfer_a,"ax",@progbits
    .align 2
    .globl transfer_a
    .type transfer_a, @function
transfer_a:
    addi sp,sp,-16
    sw s1,4(sp)
    sw ra,12(sp)
    sw s0,8(sp)
    sw s2,0(sp)
    li s1,45056
.Ltransfer_a_0:
    lw a5,0(s1)
    beq a5,zero,.Ltransfer_a_0
    fence rw, rw
    li s0,-5169152
    li a0,0
    lw s2,496(s0)
    call encode_all
    lw a5,496(s0)
    li s0,0
    sub a5,a5,s2
    sw a5,220(s1)
    lw s2,204(s1)
    lw a5,208(s1)
    slli s2,s2,1
    srli s2,s2,1
    mul s2,s2,a5
    li s1,45056
.Ltransfer_a_1:
    lw a5,280(s1)
    bltu a5,s0,.Ltransfer_a_1
    fence rw, rw
    srli a5,s0,1
    li a0,0
    mv a1,s0
    bleu s2,a5,.Ltransfer_a_2
    call distribute
    mv a1,s0
    li a0,0
    call round_worker
    andi a5,s0,1
    bne a5,zero,.Ltransfer_a_3
    addi s0,s0,1
    j .Ltransfer_a_1
.Ltransfer_a_3:
    mv a1,s0
    li a0,0
    addi s0,s0,1
    call recompute
    j .Ltransfer_a_1
.Ltransfer_a_2:
    lw ra,12(sp)
    lw s0,8(sp)
    lw s1,4(sp)
    lw s2,0(sp)
    addi sp,sp,16
    jr ra
    .size transfer_a, .-transfer_a
