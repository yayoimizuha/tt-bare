    .section .text.rescale_edge,"ax",@progbits
    .align 2
    .type rescale_edge, @function
rescale_edge:
    lw a5,4(a0)
    mv a3,a0
    slli a5,a5,1
    srli a0,a5,21
    srli a5,a5,1
    bne a0,zero,.Lrescale_edge_0
    lw a4,0(a3)
    or a0,a5,a4
    beq a0,zero,.Lrescale_edge_1
    clz a4,a4
    addi a4,a4,32
    bne a5,zero,.Lrescale_edge_2
    li a0,12
    sub a0,a0,a4
.Lrescale_edge_0:
    beq a2,zero,.Lrescale_edge_3
    add a2,a2,a0
    addi a4,a2,-1
    li a5,2045
    bgtu a4,a5,.Lrescale_edge_4
    li a4,1
    sub a4,a4,a0
    lw a6,0(a3)
    slli a7,a1,12
    addi a5,a4,-32
    srli a7,a7,12
    blt a5,zero,.Lrescale_edge_5
    sll a5,a6,a5
    li a6,0
.Lrescale_edge_6:
    li a4,-2147483648
    slli a2,a2,20
    and a1,a1,a4
    slli a5,a5,12
    srli a5,a5,12
    or a1,a1,a2
    sw a6,0(a3)
    or a1,a1,a5
    sw a1,4(a3)
    ret
.Lrescale_edge_1:
    li a0,-4096
.Lrescale_edge_3:
    ret
.Lrescale_edge_2:
    li a0,12
    clz a4,a5
    sub a0,a0,a4
    j .Lrescale_edge_0
.Lrescale_edge_4:
    li a5,45056
    li a4,1
    sw a4,440(a5)
    ret
.Lrescale_edge_5:
    li t3,31
    srli t1,a6,1
    sub t3,t3,a4
    sll a5,a7,a4
    srl a7,t1,t3
    sll a6,a6,a4
    add a5,a7,a5
    j .Lrescale_edge_6
    .size rescale_edge, .-rescale_edge
