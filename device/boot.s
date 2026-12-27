.file "entry.S"
.option norelax
.section .text.entries,"ax"
.global brisc_entry,ncrisc_entry,trisc0_entry,trisc1_entry,trisc2_entry
brisc_entry:
    li sp,0xffb01000
    call transfer_a
1:  j 1b
.org 0x100
ncrisc_entry:
    li sp,0xffb01000
    call transfer_b
2:  j 2b
.org 0x200
trisc0_entry:
    li sp,0xffb01000
    call unpack_worker
3:  j 3b
.org 0x300
trisc1_entry:
    li sp,0xffb01000
    call matrix_worker
4:  j 4b
.org 0x400
trisc2_entry:
    li sp,0xffb01000
    call sfpu_worker
5:  j 5b
.option relax
