    .section .text.raw_setup,"ax",@progbits
    .align 2
    .type raw_setup, @function
raw_setup:
    li a5,-1114112
    li a4,536870912
    sw a4,4(a5)
    li a4,65536
    addi a4,a4,-1
    sw a4,96(a5)
    li a3,256
    sw a3,112(a5)
    sw a3,200(a5)
    li a4,1048576
    sw a4,224(a5)
    sw a3,236(a5)
    addi a3,a4,24
    sw a3,256(a5)
    li a2,16
    li a3,4096
    sw a2,260(a5)
    addi a3,a3,-2040
    sw a3,288(a5)
    li a3,19
    sw a3,292(a5)
    li a3,64
    add a4,a4,a2
    sw a3,336(a5)
    sw a4,344(a5)
    tensix 0xb2050000
    tensix 0xb20c0000
    tensix 0xb21c0000
    li a5,1024
    beq a0,a5,.Lraw_setup_0
    tensix 0x5e21fc00
.Lraw_setup_1:
    li a5,-1114112
    beq a1,zero,.Lraw_setup_2
    li a4,1048576
    sw a4,48(a5)
    li a4,1
    sw a4,72(a5)
    li a4,4096
    sw zero,272(a5)
    addi a4,a4,-287
.Lraw_setup_3:
    li a5,-1114112
    sw a4,280(a5)
    sw zero,284(a5)
    sw zero,160(a5)
    tensix 0x5e803c00
    tensix 0x5480000f
    tensix 0x8a00300a
    li a5,-1572864
    addi a5,a5,4
    sw zero, 0(a5)
    lw a4, 0(a5)
    andi a4, a4, 0
    fence rw, rw
    ret
.Lraw_setup_2:
    li a4,4194304
    sw a4,48(a5)
    li a4,1
    sw a4,72(a5)
    li a4,4096
    sw zero,272(a5)
    addi a4,a4,-1919
    j .Lraw_setup_3
.Lraw_setup_0:
    tensix 0x5e2ffc00
    j .Lraw_setup_1
    .size raw_setup, .-raw_setup
