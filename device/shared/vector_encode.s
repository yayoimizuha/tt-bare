    .section .text.vector_encode,"ax",@progbits
    .align 2
    .globl vector_encode
    .type vector_encode, @function
vector_encode:
    addi sp,sp,-80
    sw s8,40(sp)
    sw a1,12(sp)
    mv s8,a0
    li a1,1
    li a0,1024
    sw s4,56(sp)
    sw s5,52(sp)
    sw s9,36(sp)
    sw ra,76(sp)
    mv s5,a2
    mv s9,a3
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
    beq s9,zero,.Lvector_encode_0
    sw s1,68(sp)
    neg s1,s4
    sw s2,64(sp)
    sw s3,60(sp)
    andi s1,s1,504
    lui s3,%hi(recips+1028)
    li s2,-1572864
    sw s0,72(sp)
    sw s6,48(sp)
    sw s7,44(sp)
    sw s10,32(sp)
    sw s11,28(sp)
    addi s1,s1,-524
    addi s3,s3,%lo(recips+1028)
    addi s2,s2,4
    li s7,0
    li s0,-1114112
    li s6,65
.Lvector_encode_1:
    srli a5,s8,4
    addi a5,a5,-1
    sw a5,304(s0)
    fence rw, rw
    tensix 0x5120000b
    tensix 0x5420000f
    tensix 0x42000281
    tensix 0xa2900002
    SFPLOAD 1, 0, 4, 7
    SFPLOAD 0, 32, 4, 7
    SFPLOADI 2, 65535, 2
    SFPAND 2, 1, 2, 1
    SFPSTORE 2, 64, 4, 7
    SFPSHFT 1, 1, -16, 5
    SFPSTORE 1, 96, 4, 7
    SFPLOADI 1, 65535, 2
    SFPAND 1, 0, 1, 1
    SFPSTORE 1, 128, 4, 7
    SFPSHFT 0, 0, -16, 7
    SFPSTORE 0, 160, 4, 7
    SFPLOAD 1, 2, 4, 7
    SFPLOAD 0, 34, 4, 7
    SFPLOADI 2, 65535, 2
    SFPAND 2, 1, 2, 1
    SFPSTORE 2, 66, 4, 7
    SFPSHFT 1, 1, -16, 5
    SFPSTORE 1, 98, 4, 7
    SFPLOADI 1, 65535, 2
    SFPAND 1, 0, 1, 1
    SFPSTORE 1, 130, 4, 7
    SFPSHFT 0, 0, -16, 7
    SFPSTORE 0, 162, 4, 7
    SFPLOAD 1, 4, 4, 7
    SFPLOAD 0, 36, 4, 7
    SFPLOADI 2, 65535, 2
    SFPAND 2, 1, 2, 1
    SFPSTORE 2, 68, 4, 7
    SFPSHFT 1, 1, -16, 5
    SFPSTORE 1, 100, 4, 7
    SFPLOADI 1, 65535, 2
    SFPAND 1, 0, 1, 1
    SFPSTORE 1, 132, 4, 7
    SFPSHFT 0, 0, -16, 7
    SFPSTORE 0, 164, 4, 7
    SFPLOAD 1, 6, 4, 7
    SFPLOAD 0, 38, 4, 7
    SFPLOADI 2, 65535, 2
    SFPAND 2, 1, 2, 1
    SFPSTORE 2, 70, 4, 7
    SFPSHFT 1, 1, -16, 5
    SFPSTORE 1, 102, 4, 7
    SFPLOADI 1, 65535, 2
    SFPAND 1, 0, 1, 1
    SFPSTORE 1, 134, 4, 7
    SFPSHFT 0, 0, -16, 7
    SFPSTORE 0, 166, 4, 7
    SFPLOAD 1, 8, 4, 7
    SFPLOAD 0, 40, 4, 7
    SFPLOADI 2, 65535, 2
    SFPAND 2, 1, 2, 1
    SFPSTORE 2, 72, 4, 7
    SFPSHFT 1, 1, -16, 5
    SFPSTORE 1, 104, 4, 7
    SFPLOADI 1, 65535, 2
    SFPAND 1, 0, 1, 1
    SFPSTORE 1, 136, 4, 7
    SFPSHFT 0, 0, -16, 7
    SFPSTORE 0, 168, 4, 7
    SFPLOAD 1, 10, 4, 7
    SFPLOAD 0, 42, 4, 7
    SFPLOADI 2, 65535, 2
    SFPAND 2, 1, 2, 1
    SFPSTORE 2, 74, 4, 7
    SFPSHFT 1, 1, -16, 5
    SFPSTORE 1, 106, 4, 7
    SFPLOADI 1, 65535, 2
    SFPAND 1, 0, 1, 1
    SFPSTORE 1, 138, 4, 7
    SFPSHFT 0, 0, -16, 7
    SFPSTORE 0, 170, 4, 7
    SFPLOAD 1, 12, 4, 7
    SFPLOAD 0, 44, 4, 7
    SFPLOADI 2, 65535, 2
    SFPAND 2, 1, 2, 1
    SFPSTORE 2, 76, 4, 7
    SFPSHFT 1, 1, -16, 5
    SFPSTORE 1, 108, 4, 7
    SFPLOADI 1, 65535, 2
    SFPAND 1, 0, 1, 1
    SFPSTORE 1, 140, 4, 7
    SFPSHFT 0, 0, -16, 7
    SFPSTORE 0, 172, 4, 7
    SFPLOAD 1, 14, 4, 7
    SFPLOAD 0, 46, 4, 7
    SFPLOADI 2, 65535, 2
    SFPAND 2, 1, 2, 1
    SFPSTORE 2, 78, 4, 7
    SFPSHFT 1, 1, -16, 5
    SFPSTORE 1, 110, 4, 7
    SFPLOADI 1, 65535, 2
    SFPAND 1, 0, 1, 1
    SFPSTORE 1, 142, 4, 7
    SFPSHFT 0, 0, -16, 7
    SFPSTORE 0, 174, 4, 7
    SFPLOAD 1, 16, 4, 7
    SFPLOAD 0, 48, 4, 7
    SFPLOADI 2, 65535, 2
    SFPAND 2, 1, 2, 1
    SFPSTORE 2, 80, 4, 7
    SFPSHFT 1, 1, -16, 5
    SFPSTORE 1, 112, 4, 7
    SFPLOADI 1, 65535, 2
    SFPAND 1, 0, 1, 1
    SFPSTORE 1, 144, 4, 7
    SFPSHFT 0, 0, -16, 7
    SFPSTORE 0, 176, 4, 7
    SFPLOAD 1, 18, 4, 7
    SFPLOAD 0, 50, 4, 7
    SFPLOADI 2, 65535, 2
    SFPAND 2, 1, 2, 1
    SFPSTORE 2, 82, 4, 7
    SFPSHFT 1, 1, -16, 5
    SFPSTORE 1, 114, 4, 7
    SFPLOADI 1, 65535, 2
    SFPAND 1, 0, 1, 1
    SFPSTORE 1, 146, 4, 7
    SFPSHFT 0, 0, -16, 7
    SFPSTORE 0, 178, 4, 7
    SFPLOAD 1, 20, 4, 7
    SFPLOAD 0, 52, 4, 7
    SFPLOADI 2, 65535, 2
    SFPAND 2, 1, 2, 1
    SFPSTORE 2, 84, 4, 7
    SFPSHFT 1, 1, -16, 5
    SFPSTORE 1, 116, 4, 7
    SFPLOADI 1, 65535, 2
    SFPAND 1, 0, 1, 1
    SFPSTORE 1, 148, 4, 7
    SFPSHFT 0, 0, -16, 7
    SFPSTORE 0, 180, 4, 7
    SFPLOAD 1, 22, 4, 7
    SFPLOAD 0, 54, 4, 7
    SFPLOADI 2, 65535, 2
    SFPAND 2, 1, 2, 1
    SFPSTORE 2, 86, 4, 7
    SFPSHFT 1, 1, -16, 5
    SFPSTORE 1, 118, 4, 7
    SFPLOADI 1, 65535, 2
    SFPAND 1, 0, 1, 1
    SFPSTORE 1, 150, 4, 7
    SFPSHFT 0, 0, -16, 7
    SFPSTORE 0, 182, 4, 7
    SFPLOAD 1, 24, 4, 7
    SFPLOAD 0, 56, 4, 7
    SFPLOADI 2, 65535, 2
    SFPAND 2, 1, 2, 1
    SFPSTORE 2, 88, 4, 7
    SFPSHFT 1, 1, -16, 5
    SFPSTORE 1, 120, 4, 7
    SFPLOADI 1, 65535, 2
    SFPAND 1, 0, 1, 1
    SFPSTORE 1, 152, 4, 7
    SFPSHFT 0, 0, -16, 7
    SFPSTORE 0, 184, 4, 7
    SFPLOAD 1, 26, 4, 7
    SFPLOAD 0, 58, 4, 7
    SFPLOADI 2, 65535, 2
    SFPAND 2, 1, 2, 1
    SFPSTORE 2, 90, 4, 7
    SFPSHFT 1, 1, -16, 5
    SFPSTORE 1, 122, 4, 7
    SFPLOADI 1, 65535, 2
    SFPAND 1, 0, 1, 1
    SFPSTORE 1, 154, 4, 7
    SFPSHFT 0, 0, -16, 7
    SFPSTORE 0, 186, 4, 7
    SFPLOAD 1, 28, 4, 7
    SFPLOAD 0, 60, 4, 7
    SFPLOADI 2, 65535, 2
    SFPAND 2, 1, 2, 1
    SFPSTORE 2, 92, 4, 7
    SFPSHFT 1, 1, -16, 5
    SFPSTORE 1, 124, 4, 7
    SFPLOADI 1, 65535, 2
    SFPAND 1, 0, 1, 1
    SFPSTORE 1, 156, 4, 7
    SFPSHFT 0, 0, -16, 7
    SFPSTORE 0, 188, 4, 7
    SFPLOAD 1, 30, 4, 7
    SFPLOAD 0, 62, 4, 7
    SFPLOADI 2, 65535, 2
    SFPAND 2, 1, 2, 1
    SFPSTORE 2, 94, 4, 7
    SFPSHFT 1, 1, -16, 5
    SFPSTORE 1, 126, 4, 7
    SFPLOADI 1, 65535, 2
    SFPAND 1, 0, 1, 1
    SFPSTORE 1, 158, 4, 7
    SFPSHFT 0, 0, -16, 7
    SFPSTORE 0, 190, 4, 7
    tensix 0xa2960800
    lw a5,12(sp)
    add s11,a5,s7
    lui a5,%hi(recips+524)
    addi s10,a5,%lo(recips+524)
    j .Lvector_encode_2
.Lvector_encode_3:
    call residues_04
.Lvector_encode_4:
    srli a4,s11,4
    addi a4,a4,-1
    sw a4,276(s0)
    fence rw, rw
    tensix 0x508400c0
    tensix 0x41000000
    tensix 0x508400c4
    tensix 0x41000000
    tensix 0x508400c8
    tensix 0x41000000
    tensix 0x508400cc
    tensix 0x41000000
    tensix 0x508400d0
    tensix 0x41000000
    tensix 0x508400d4
    tensix 0x41000000
    tensix 0x508400d8
    tensix 0x41000000
    tensix 0x508400dc
    tensix 0x41000001
    sw zero, 0(s2)
    lw a4, 0(s2)
    andi a4, a4, 0
    fence rw, rw
    addi s10,s10,24
    add s11,s11,s5
    beq s3,s10,.Lvector_encode_5
.Lvector_encode_2:
    add a0,s1,s10
    beq s4,zero,.Lvector_encode_3
    lw a4,0(s10)
    bleu a4,s6,.Lvector_encode_3
    call residues_14
    j .Lvector_encode_4
.Lvector_encode_5:
    li a5,4096
    addi s7,s7,512
    add s8,s8,a5
    bgtu s9,s7,.Lvector_encode_1
    lw s0,72(sp)
    lw s1,68(sp)
    lw s2,64(sp)
    lw s3,60(sp)
    lw s6,48(sp)
    lw s7,44(sp)
    lw s10,32(sp)
    lw s11,28(sp)
.Lvector_encode_0:
    tensix 0x910000c1
    tensix 0x910000d1
    tensix 0x910000e1
    tensix 0xa2960800
    lw ra,76(sp)
    lw s4,56(sp)
    lw s5,52(sp)
    lw s8,40(sp)
    lw s9,36(sp)
    addi sp,sp,80
    jr ra
    .size vector_encode, .-vector_encode
