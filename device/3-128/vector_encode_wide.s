    .section .encoder,"ax",@progbits
    .align 2
    .globl vector_encode_wide
    .type vector_encode_wide, @function
vector_encode_wide:
    addi sp,sp,-80
    sw s7,44(sp)
    sw a1,8(sp)
    mv s7,a0
    li a1,1
    li a0,1024
    sw s0,72(sp)
    sw s4,56(sp)
    sw s5,52(sp)
    sw ra,76(sp)
    mv s5,a2
    mv s0,a3
    sw a3,12(sp)
    mv s4,a4
    call raw_setup
    tensix 0x71020900
    tensix 0x71089804
    tensix 0x91000000
    tensix 0x91840041
    tensix 0x71020900
    tensix 0x71089805
    tensix 0x91000010
    tensix 0x91850051
    tensix 0x71020900
    tensix 0x71089806
    tensix 0x91000020
    tensix 0x91860061
    tensix 0x71020900
    tensix 0x71089807
    tensix 0x91000030
    tensix 0x91870071
    tensix 0x91000081
    tensix 0x8f000000
    beq s0,zero,.Lvector_encode_wide_0
    sw s2,64(sp)
    neg s2,s4
    sw s1,68(sp)
    sw s3,60(sp)
    andi s2,s2,672
    lui s3,%hi(wide_recips+1372)
    li s1,-1114112
    li s0,-1572864
    sw s6,48(sp)
    sw s8,40(sp)
    sw s10,32(sp)
    sw s9,36(sp)
    sw s11,28(sp)
    addi s2,s2,-700
    addi s3,s3,%lo(wide_recips+1372)
    addi s10,s1,196
    addi s0,s0,4
    li s8,0
    li s6,65
.Lvector_encode_wide_1:
    srli a5,s7,4
    addi a5,a5,-1
    sw a5,304(s1)
    fence rw, rw
    tensix 0x5120000b
    tensix 0x5420000f
    tensix 0x42000281
    tensix 0xa2900002
    sw zero, 0(s0)
    lw a5, 0(s0)
    andi a5, a5, 0
    fence rw, rw
    li a5,4096
    sw a5,0(s10)
    tensix 0x5e27fc00
    add a5,s7,a5
    srli a5,a5,4
    addi a5,a5,-1
    sw a5,304(s1)
    fence rw, rw
    tensix 0x5120000b
    tensix 0x5420000f
    tensix 0x42000281
    tensix 0xa2900002
    sw zero, 0(s0)
    lw a5, 0(s0)
    andi a5, a5, 0
    fence rw, rw
    sw zero,0(s10)
    tensix 0x5e2ffc00
    call split_wide
    lw a5,8(sp)
    add s9,a5,s8
    lui a5,%hi(wide_recips+700)
    addi s11,a5,%lo(wide_recips+700)
    j .Lvector_encode_wide_2
.Lvector_encode_wide_3:
    call residues_06
.Lvector_encode_wide_4:
    srli a4,s9,4
    addi a4,a4,-1
    sw a4,276(s1)
    fence rw, rw
    tensix 0x50840020
    tensix 0x41000000
    tensix 0x50840024
    tensix 0x41000000
    tensix 0x50840028
    tensix 0x41000000
    tensix 0x5084002c
    tensix 0x41000000
    tensix 0x50840030
    tensix 0x41000000
    tensix 0x50840034
    tensix 0x41000000
    tensix 0x50840038
    tensix 0x41000000
    tensix 0x5084003c
    tensix 0x41000001
    sw zero, 0(s0)
    lw a4, 0(s0)
    andi a4, a4, 0
    fence rw, rw
    addi s11,s11,32
    add s9,s9,s5
    beq s3,s11,.Lvector_encode_wide_5
.Lvector_encode_wide_2:
    add a0,s2,s11
    beq s4,zero,.Lvector_encode_wide_3
    lw a4,0(s11)
    bleu a4,s6,.Lvector_encode_wide_3
    call residues_16
    j .Lvector_encode_wide_4
.Lvector_encode_wide_5:
    li a5,8192
    addi a5,a5,-2048
    add s7,s7,a5
    lw a5,12(sp)
    addi s8,s8,512
    bgtu a5,s8,.Lvector_encode_wide_1
    lw s1,68(sp)
    lw s2,64(sp)
    lw s3,60(sp)
    lw s6,48(sp)
    lw s8,40(sp)
    lw s9,36(sp)
    lw s10,32(sp)
    lw s11,28(sp)
.Lvector_encode_wide_0:
    tensix 0x910000c1
    tensix 0x910000d1
    tensix 0x910000e1
    tensix 0xa2960800
    lw ra,76(sp)
    lw s0,72(sp)
    lw s4,56(sp)
    lw s5,52(sp)
    lw s7,44(sp)
    addi sp,sp,80
    jr ra
    .size vector_encode_wide, .-vector_encode_wide
