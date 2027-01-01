#include "codegen/abi.h"
#include "codegen/image.h"
#include "encoding.h"
#include "sema/mir/mir.h"
#include "sema/program/checked.h"
#include "sema/program/intrinsic.h"
#include "sema/program/ty.h"
#include "sema/types/type.h"
#include "sema/value/builtin.h"
#include "source/text.h"
#include "syntax/node.h"
#include <assert.h>
#include <string.h>

// What encodes one instruction is the files' own.
#include "codegen/code.h"
#include "codegen/x86.c" // NOLINT(bugprone-suspicious-include)
#include "codegen/x86.h"
#include "codegen/x86_ops.c" // NOLINT(bugprone-suspicious-include)
#include "target/platform.h"

// Leaves out how the operands come to their registers, which is as long for each constant.
static void without_loads(const X86 *e, size_t count) {
    enum { CONSTANT = 10, COPY_TO_RCX = 3 };
    const size_t loads = count * CONSTANT + (count - 1) * COPY_TO_RCX;
    memmove(e->code.out->data, e->code.out->data + loads, e->code.out->length - loads);
    e->code.out->length -= loads;
}
static void calculated(X86 *e, Tag op, const char *type) {
    Tested t = {0};
    tested_operator(&t, op, type);
    // What it checks is then as short as where a conversion is asked if it fits.
    e->code.is_asked = true;
    x86_calculate(e, &t.instruction);
    e->code.is_asked = false;
    without_loads(e, op == V_NEG || op == V_NOT ? 1 : 2);
}
static void built_in(X86 *e, Builtin op, const char *type) {
    Tested t = {0};
    tested_builtin(&t, op, type, type);
    x86_intrinsic(e, &t.instruction);
    // The other two of `mul_add` go from RAX to the registers of floats.
    without_loads(e, 1 + method_arity(op));
    if (op == MUL_ADD) {
        memmove(e->code.out->data, e->code.out->data + 4, e->code.out->length - 4);
        e->code.out->length -= 4;
    }
}
static void converted(X86 *e, Builtin op, const char *from, const char *to) {
    Tested t = {0};
    tested_builtin(&t, op, from, to);
    e->code.is_asked = op == FITS;
    convert(e, &t.instruction);
    e->code.is_asked = false;
}

static const Target linux_x86 = {.arch = ARCH_X86_64, .os = OS_LINUX};
static void body_of(X86 *e, Intrinsic op) {
    Function runtime = {.arity = 1, .result = {.kind = UNIT}, .intrinsic = op};
    const Link link = {.checked = checked_with(e->code.out->arena, linux_x86, &runtime)};
    const Link *before = e->code.link;
    e->code.link = &link;
    (void)primitive_body(e, &runtime);
    e->code.link = before;
}
static void jumped(const X86 *e, size_t to) {
    BYTES(e->code.out, "\xe9");
    set_displacement(e->code.out, displacement(e->code.out), to);
}

static void places(X86 *e) {
    Buffer *out = e->code.out;
    const Type numbers = tested_numbers(out->arena), slice = {.kind = SLICE_TYPE};
    assert(numbers.kind == ARRAY_TYPE);
    const Member member = {.offset = 24};
    const Projection field = {.kind = FIELD_PATH, .step.member = &member};
    const Projection pointer = {.kind = DEREF_PATH};
    const Projection target = {.kind = BYTE_PATH, .parent = &pointer, .step.offset = 1024};
    const Projection item = {.kind = INDEX_PATH, .step.range.start = FAR, .container = numbers};
    const Projection item_there = {
        .kind = INDEX_PATH, .parent = &target, .step.range.start = FAR, .container = numbers};
    const Projection inner = {.kind = FIELD_PATH, .parent = &item_there, .step.member = &member};
    const Type vast = array_of(out->arena, primitive("u8"), (Argument){.bits = UINT64_C(1) << 31U});
    const Projection vast_item = {.kind = INDEX_PATH,
                                  .step.range.start = FAR,
                                  .container = array_of(out->arena, vast, (Argument){.bits = 2})};
    const Projection range = {.kind = RANGE_PATH, .step.range = {.start = FAR, .end = NEAR}};
    const Place near_place = slot_place(e, NEAR);
    // The registers that stand for a place, each of which has a form of its own, and the ends of a
    // distance of one byte.
    access(out, wide | mov_in, RAX, (Place){.base = RSI});
    IS(e->code.out,
       "\x48\x8b\x06"); // mov rax, qword ptr [rsi]
    access(out, wide | mov_in, RAX, (Place){.base = RBP});
    IS(e->code.out,
       "\x48\x8b\x45\x00"); // mov rax, qword ptr [rbp]
    access(out, wide | mov_in, RCX, (Place){.base = RSP});
    IS(e->code.out,
       "\x48\x8b\x0c\x24"); // mov rcx, qword ptr [rsp]
    access(out, wide | mov_out, R10, (Place){.base = R11, .offset = 127});
    IS(e->code.out,
       "\x4d\x89\x53\x7f"); // mov qword ptr [r11 + 127], r10
    access(out, mov_out, R10, (Place){.base = RDI, .offset = 128});
    IS(e->code.out,
       "\x44\x89\x97\x80\x00\x00\x00"); // mov dword ptr [rdi + 128], r10d
    access(out, mov_out, RAX, (Place){.base = RSP, .offset = 0 - (size_t)128});
    IS(e->code.out,
       "\x89\x44\x24\x80"); // mov dword ptr [rsp - 128], eax
    access(out, mov_out, RAX, (Place){.base = RSP, .offset = 0 - (size_t)129});
    IS(e->code.out,
       "\x89\x84\x24\x7f\xff\xff\xff"); // mov dword ptr [rsp - 129], eax
    access(out, mov_out, RAX, (Place){.base = RSI, .offset = INT32_MAX});
    IS(e->code.out,
       "\x89\x86\xff\xff\xff\x7f"); // mov dword ptr [rsi + 2^31 - 1], eax
    access(out, mov_out, RAX, (Place){.base = RSI, .offset = 0 - (UINT64_C(1) << 31U)});
    IS(e->code.out,
       "\x89\x86\x00\x00\x00\x80"); // mov dword ptr [rsi - 2^31], eax
    // The least and the greatest distance that no instruction holds.
    access(out, mov_out, RAX, (Place){.base = RSI, .offset = UINT64_C(1) << 31U});
    IS(e->code.out,
       "\x49\xba\x00\x00\x00\x80\x00\x00\x00\x00" // movabs r10, 2^31
       "\x42\x89\x04\x16");                       // mov dword ptr [rsi + r10], eax
    access(out, after_66 | mov_in, RCX,
           (Place){.base = R11, .offset = 0 - (UINT64_C(1) << 31U) - 1});
    IS(e->code.out,
       "\x49\xba\xff\xff\xff\x7f\xff\xff\xff\xff" // movabs r10, -2^31 - 1
       "\x66\x43\x8b\x0c\x13");                   // mov cx, word ptr [r11 + r10]
    access(out, wide | mov_out, R11, (Place){.base = RBP, .offset = UINT64_C(1) << 32U});
    IS(e->code.out,
       "\x49\xba\x00\x00\x00\x00\x01\x00\x00\x00" // movabs r10, 2^32
       "\x4e\x89\x5c\x15\x00");                   // mov qword ptr [rbp + r10], r11
    take_address(out, RSI, (Place){.base = RSI, .offset = 1});
    IS(e->code.out,
       "\x48\x8d\x76\x01"); // lea rsi, [rsi + 1]
    take_address(out, RSI, (Place){.base = RSI});
    IS(e->code.out, "");
    take_address(out, R11, place(e, NEAR, NULL));
    IS(e->code.out,
       "\x4c\x8d\x9d\x01\xf0\xff\xff"); // lea r11, [rbp - 4095]
    take_address(out, R11, place(e, FAR, NULL));
    IS(e->code.out,
       "\x4c\x8d\x9d\x00\xf0\xff\xff"); // lea r11, [rbp - 4096]
    take_address(out, RAX, place(e, NEAR, &field));
    IS(e->code.out,
       "\x48\x8d\x85\x19\xf0\xff\xff"); // lea rax, [rbp - 4071]
    take_address(out, RAX, place(e, NEAR, &target));
    IS(e->code.out,
       "\x4c\x8b\x9d\x01\xf0\xff\xff"   // mov r11, qword ptr [rbp - 4095]
       "\x49\x8d\x83\x00\x04\x00\x00"); // lea rax, [r11 + 1024]
    take_address(out, RAX, place(e, NEAR, &item));
    IS(e->code.out,
       "\x4c\x8d\x9d\x01\xf0\xff\xff"                 // lea r11, [rbp - 4095]
       "\x4c\x69\x95\x00\xf0\xff\xff\x00\x04\x00\x00" // imul r10, qword ptr [rbp - 4096], 1024
       "\x4d\x01\xd3"                                 // add r11, r10
       "\x49\x8d\x03");                               // lea rax, [r11]
    take_address(out, RAX, place(e, NEAR, &inner));
    IS(e->code.out,
       "\x4c\x8b\x9d\x01\xf0\xff\xff"                 // mov r11, qword ptr [rbp - 4095]
       "\x4d\x8d\x9b\x00\x04\x00\x00"                 // lea r11, [r11 + 1024]
       "\x4c\x69\x95\x00\xf0\xff\xff\x00\x04\x00\x00" // imul r10, qword ptr [rbp - 4096], 1024
       "\x4d\x01\xd3"                                 // add r11, r10
       "\x49\x8d\x43\x18");                           // lea rax, [r11 + 24]
    take_address(out, RAX, place(e, NEAR, &vast_item));
    IS(e->code.out,
       "\x4c\x8d\x9d\x01\xf0\xff\xff"             // lea r11, [rbp - 4095]
       "\x49\xba\x00\x00\x00\x80\x00\x00\x00\x00" // movabs r10, 2^31
       "\x4c\x0f\xaf\x95\x00\xf0\xff\xff"         // imul r10, qword ptr [rbp - 4096]
       "\x4d\x01\xd3"                             // add r11, r10
       "\x49\x8d\x03");                           // lea rax, [r11]
    load_memory(out, near_place, 0);
    IS(e->code.out,
       "\x31\xc0"); // xor eax, eax
    load_memory(out, near_place, 1);
    IS(e->code.out,
       "\x0f\xb6\x85\x01\xf0\xff\xff"); // movzx eax, byte ptr [rbp - 4095]
    load_memory(out, near_place, 2);
    IS(e->code.out,
       "\x0f\xb7\x85\x01\xf0\xff\xff"); // movzx eax, word ptr [rbp - 4095]
    load_memory(out, near_place, 4);
    IS(e->code.out,
       "\x8b\x85\x01\xf0\xff\xff"); // mov eax, dword ptr [rbp - 4095]
    load_memory(out, near_place, 8);
    IS(e->code.out,
       "\x48\x8b\x85\x01\xf0\xff\xff"); // mov rax, qword ptr [rbp - 4095]
    x86_load(e, (Operand){.type = primitive("i17"), .slot = NEAR});
    IS(e->code.out,
       "\x8b\x85\x01\xf0\xff\xff" // mov eax, dword ptr [rbp - 4095]
       "\x48\xc1\xe0\x2f"         // shl rax, 47
       "\x48\xc1\xf8\x2f");       // sar rax, 47
    x86_load(e, constant("i7", 0x7f));
    IS(e->code.out,
       "\x48\xb8\xff\xff\xff\xff\xff\xff\xff\xff"); // movabs rax, -1
    x86_load(e, constant("u7", 0x7f));
    IS(e->code.out,
       "\x48\xb8\x7f\x00\x00\x00\x00\x00\x00\x00"); // movabs rax, 0x7f
    store(e, NEAR, NULL, 0, 1);
    IS(e->code.out,
       "\x88\x85\x01\xf0\xff\xff"); // mov byte ptr [rbp - 4095], al
    store(e, NEAR, NULL, 0, 2);
    IS(e->code.out,
       "\x66\x89\x85\x01\xf0\xff\xff"); // mov word ptr [rbp - 4095], ax
    store(e, NEAR, NULL, 0, 4);
    IS(e->code.out,
       "\x89\x85\x01\xf0\xff\xff"); // mov dword ptr [rbp - 4095], eax
    store(e, NEAR, NULL, 1024, 8);
    IS(e->code.out,
       "\x48\x89\x85\x01\xf4\xff\xff"); // mov qword ptr [rbp - 3071], rax
    copy_bytes(out, (Place){.base = RSI}, near_place, 31);
    IS(e->code.out,
       "\x48\x8b\x06"                 // mov rax, qword ptr [rsi]
       "\x48\x89\x85\x01\xf0\xff\xff" // mov qword ptr [rbp - 4095], rax
       "\x48\x8b\x46\x08"             // mov rax, qword ptr [rsi + 8]
       "\x48\x89\x85\x09\xf0\xff\xff" // mov qword ptr [rbp - 4087], rax
       "\x48\x8b\x46\x10"             // mov rax, qword ptr [rsi + 16]
       "\x48\x89\x85\x11\xf0\xff\xff" // mov qword ptr [rbp - 4079], rax
       "\x8b\x46\x18"                 // mov eax, dword ptr [rsi + 24]
       "\x89\x85\x19\xf0\xff\xff"     // mov dword ptr [rbp - 4071], eax
       "\x66\x8b\x46\x1c"             // mov ax, word ptr [rsi + 28]
       "\x66\x89\x85\x1d\xf0\xff\xff" // mov word ptr [rbp - 4067], ax
       "\x8a\x46\x1e"                 // mov al, byte ptr [rsi + 30]
       "\x88\x85\x1f\xf0\xff\xff");   // mov byte ptr [rbp - 4065], al
    copy_bytes(out, (Place){.base = RSI}, near_place, 65);
    IS(e->code.out,
       "\x48\x8d\xbd\x01\xf0\xff\xff" // lea rdi, [rbp - 4095]
       "\xb9\x41\x00\x00\x00"         // mov ecx, 65
       "\xf3\xa4");                   // rep movsb
    copy_bytes(out, (Place){.base = RSI}, near_place, INT32_MAX);
    IS(e->code.out,
       "\x48\x8d\xbd\x01\xf0\xff\xff" // lea rdi, [rbp - 4095]
       "\xb9\xff\xff\xff\x7f"         // mov ecx, 2^31 - 1
       "\xf3\xa4");                   // rep movsb
    copy_bytes(out, (Place){.base = RSI}, near_place, (UINT64_C(1) << 32U) + 8);
    IS(e->code.out,
       "\x48\x8d\xbd\x01\xf0\xff\xff"             // lea rdi, [rbp - 4095]
       "\x48\xb9\x08\x00\x00\x00\x01\x00\x00\x00" // movabs rcx, 2^32 + 8
       "\xf3\xa4");                               // rep movsb
    sequence_length(e, (Operand){.type = numbers, .slot = NEAR});
    IS(e->code.out,
       "\x48\xb8\x03\x00\x00\x00\x00\x00\x00\x00"); // movabs rax, 3
    sequence_length(e, (Operand){.type = slice, .slot = NEAR, .field = &range});
    IS(e->code.out,
       "\x48\x8b\x85\x01\xf0\xff\xff"   // mov rax, [rbp - 4095]
       "\x48\x2b\x85\x00\xf0\xff\xff"); // sub rax, [rbp - 4096]
    sequence_length(e, (Operand){.type = slice, .slot = NEAR, .field = &pointer});
    IS(e->code.out,
       "\x48\x8b\x85\x09\xf0\xff\xff"); // mov rax, qword ptr [rbp - 4087]
}
static void stack(X86 *e) {
    reserve_stack(e, 0);
    IS(e->code.out, "");
    reserve_stack(e, 1024);
    IS(e->code.out,
       "\x48\x81\xec\x00\x04\x00\x00" // sub rsp, 1024
       "\x85\x04\x24");               // test [rsp], eax
    reserve_stack(e, 8192 + 1024);
    IS(e->code.out,
       "\x41\xbb\x02\x00\x00\x00"     // mov r11d,2
       "\x48\x81\xec\x00\x10\x00\x00" // sub rsp,4096
       "\x85\x04\x24"                 // test dword ptr [rsp],eax
       "\x41\xff\xcb"                 // dec r11d
       "\x75\xf1"                     // jne .-13
       "\x48\x81\xec\x00\x04\x00\x00" // sub rsp,1024
       "\x85\x04\x24");               // test dword ptr [rsp],eax
    prologue(e->code.out);
    IS(e->code.out,
       "\x55"           // push rbp
       "\x48\x89\xe5"); // mov rbp, rsp
    epilogue(e);
    IS(e->code.out,
       "\xc9"   // leave
       "\xc3"); // ret
}
static void operators(X86 *e) {
    calculated(e, V_ADD, "i7");
    IS(e->code.out,
       "\x48\x01\xc8"     // add rax, rcx
       "\x0f\x91\xc2"     // setno dl
       "\x41\x20\xd0"     // and r8b, dl
       "\x48\x89\xc1"     // mov rcx, rax
       "\x48\xc1\xe0\x39" // shl rax, 57
       "\x48\xc1\xf8\x39" // sar rax, 57
       "\x48\x39\xc8"     // cmp rax, rcx
       "\x0f\x94\xc2"     // sete dl
       "\x41\x20\xd0");   // and r8b, dl
    calculated(e, V_ADD, "u64");
    IS(e->code.out,
       "\x48\x01\xc8"   // add rax, rcx
       "\x0f\x93\xc2"   // setae dl
       "\x41\x20\xd0"); // and r8b, dl
    calculated(e, V_SUB, "i64");
    IS(e->code.out,
       "\x48\x29\xc8"   // sub rax, rcx
       "\x0f\x91\xc2"   // setno dl
       "\x41\x20\xd0"); // and r8b, dl
    calculated(e, V_SUB, "u7");
    IS(e->code.out,
       "\x48\x29\xc8"     // sub rax, rcx
       "\x0f\x93\xc2"     // setae dl
       "\x41\x20\xd0"     // and r8b, dl
       "\x48\x89\xc1"     // mov rcx, rax
       "\x48\xc1\xe0\x39" // shl rax, 57
       "\x48\xc1\xe8\x39" // shr rax, 57
       "\x48\x39\xc8"     // cmp rax, rcx
       "\x0f\x94\xc2"     // sete dl
       "\x41\x20\xd0");   // and r8b, dl
    calculated(e, V_MUL, "i64");
    IS(e->code.out,
       "\x48\x0f\xaf\xc1" // imul rax, rcx
       "\x0f\x91\xc2"     // setno dl
       "\x41\x20\xd0");   // and r8b, dl
    calculated(e, V_MUL, "u64");
    IS(e->code.out,
       "\x48\xf7\xe1"   // mul rcx
       "\x0f\x93\xc2"   // setae dl
       "\x41\x20\xd0"); // and r8b, dl
    calculated(e, V_DIV, "i64");
    IS(e->code.out,
       "\x48\x85\xc9"             // test rcx, rcx
       "\x0f\x95\xc2"             // setne dl
       "\x41\x20\xd0"             // and r8b, dl
       "\x48\x83\xf9\xff"         // cmp rcx, -1
       "\x0f\x85\x0e\x00\x00\x00" // jne .+20
       "\x48\xf7\xd8"             // neg rax
       "\x0f\x91\xc2"             // setno dl
       "\x41\x20\xd0"             // and r8b, dl
       "\xe9\x05\x00\x00\x00"     // jmp .+10
       "\x48\x99"                 // cqo
       "\x48\xf7\xf9");           // idiv rcx
    calculated(e, V_REM, "i64");
    IS(e->code.out,
       "\x48\x85\xc9"             // test rcx, rcx
       "\x0f\x95\xc2"             // setne dl
       "\x41\x20\xd0"             // and r8b, dl
       "\x48\x83\xf9\xff"         // cmp rcx, -1
       "\x0f\x85\x07\x00\x00\x00" // jne .+13
       "\x31\xd2"                 // xor edx, edx
       "\xe9\x05\x00\x00\x00"     // jmp .+10
       "\x48\x99"                 // cqo
       "\x48\xf7\xf9"             // idiv rcx
       "\x48\x89\xd0");           // mov rax, rdx
    calculated(e, V_DIV, "u64");
    IS(e->code.out,
       "\x48\x85\xc9"   // test rcx, rcx
       "\x0f\x95\xc2"   // setne dl
       "\x41\x20\xd0"   // and r8b, dl
       "\x31\xd2"       // xor edx, edx
       "\x48\xf7\xf1"); // div rcx
    calculated(e, V_REM, "u64");
    IS(e->code.out,
       "\x48\x85\xc9"   // test rcx, rcx
       "\x0f\x95\xc2"   // setne dl
       "\x41\x20\xd0"   // and r8b, dl
       "\x31\xd2"       // xor edx, edx
       "\x48\xf7\xf1"   // div rcx
       "\x48\x89\xd0"); // mov rax, rdx
    calculated(e, V_BIT_AND, "u64");
    IS(e->code.out,
       "\x48\x21\xc8"); // and rax, rcx
    calculated(e, V_BIT_OR, "u64");
    IS(e->code.out,
       "\x48\x09\xc8"); // or rax, rcx
    calculated(e, V_BIT_XOR, "u64");
    IS(e->code.out,
       "\x48\x31\xc8"); // xor rax, rcx
    calculated(e, V_SHL, "u7");
    IS(e->code.out,
       "\x48\x83\xf9\x07"   // cmp rcx, 7
       "\x0f\x92\xc2"       // setb dl
       "\x41\x20\xd0"       // and r8b, dl
       "\x48\xd3\xe0"       // shl rax, cl
       "\x48\xc1\xe0\x39"   // shl rax, 57
       "\x48\xc1\xe8\x39"); // shr rax, 57
    calculated(e, V_SHR, "i64");
    IS(e->code.out,
       "\x48\x83\xf9\x40" // cmp rcx, 64
       "\x0f\x92\xc2"     // setb dl
       "\x41\x20\xd0"     // and r8b, dl
       "\x48\xd3\xf8");   // sar rax, cl
    calculated(e, V_SHR, "u64");
    IS(e->code.out,
       "\x48\x83\xf9\x40" // cmp rcx, 64
       "\x0f\x92\xc2"     // setb dl
       "\x41\x20\xd0"     // and r8b, dl
       "\x48\xd3\xe8");   // shr rax, cl
    calculated(e, V_NEG, "i64");
    IS(e->code.out,
       "\x48\xf7\xd8"   // neg rax
       "\x0f\x91\xc2"   // setno dl
       "\x41\x20\xd0"); // and r8b, dl
    calculated(e, V_NOT, "u7");
    IS(e->code.out,
       "\x48\xf7\xd0"       // not rax
       "\x48\xc1\xe0\x39"   // shl rax, 57
       "\x48\xc1\xe8\x39"); // shr rax, 57
    calculated(e, V_EQ, "i64");
    IS(e->code.out,
       "\x48\x39\xc8"   // cmp rax, rcx
       "\x0f\x94\xc0"   // sete al
       "\x0f\xb6\xc0"); // movzx eax, al
    calculated(e, V_EQ, "u64");
    IS(e->code.out,
       "\x48\x39\xc8"   // cmp rax, rcx
       "\x0f\x94\xc0"   // sete al
       "\x0f\xb6\xc0"); // movzx eax, al
    calculated(e, V_EQ, "f64");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0" // movq xmm0, rax
       "\x66\x48\x0f\x6e\xc9" // movq xmm1, rcx
       "\xf2\x0f\xc2\xc1\x00" // cmpsd xmm0, xmm1, 0
       "\x66\x0f\x7e\xc0"     // movd eax, xmm0
       "\x83\xe0\x01");       // and eax, 1
    calculated(e, V_NE, "i64");
    IS(e->code.out,
       "\x48\x39\xc8"   // cmp rax, rcx
       "\x0f\x95\xc0"   // setne al
       "\x0f\xb6\xc0"); // movzx eax, al
    calculated(e, V_NE, "u64");
    IS(e->code.out,
       "\x48\x39\xc8"   // cmp rax, rcx
       "\x0f\x95\xc0"   // setne al
       "\x0f\xb6\xc0"); // movzx eax, al
    calculated(e, V_NE, "f64");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0" // movq xmm0, rax
       "\x66\x48\x0f\x6e\xc9" // movq xmm1, rcx
       "\xf2\x0f\xc2\xc1\x04" // cmpsd xmm0, xmm1, 4
       "\x66\x0f\x7e\xc0"     // movd eax, xmm0
       "\x83\xe0\x01");       // and eax, 1
    calculated(e, V_LT, "i64");
    IS(e->code.out,
       "\x48\x39\xc8"   // cmp rax, rcx
       "\x0f\x9c\xc0"   // setl al
       "\x0f\xb6\xc0"); // movzx eax, al
    calculated(e, V_LT, "u64");
    IS(e->code.out,
       "\x48\x39\xc8"   // cmp rax, rcx
       "\x0f\x92\xc0"   // setb al
       "\x0f\xb6\xc0"); // movzx eax, al
    calculated(e, V_LT, "f64");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0" // movq xmm0, rax
       "\x66\x48\x0f\x6e\xc9" // movq xmm1, rcx
       "\xf2\x0f\xc2\xc1\x01" // cmpsd xmm0, xmm1, 1
       "\x66\x0f\x7e\xc0"     // movd eax, xmm0
       "\x83\xe0\x01");       // and eax, 1
    calculated(e, V_LE, "i64");
    IS(e->code.out,
       "\x48\x39\xc8"   // cmp rax, rcx
       "\x0f\x9e\xc0"   // setle al
       "\x0f\xb6\xc0"); // movzx eax, al
    calculated(e, V_LE, "u64");
    IS(e->code.out,
       "\x48\x39\xc8"   // cmp rax, rcx
       "\x0f\x96\xc0"   // setbe al
       "\x0f\xb6\xc0"); // movzx eax, al
    calculated(e, V_LE, "f64");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0" // movq xmm0, rax
       "\x66\x48\x0f\x6e\xc9" // movq xmm1, rcx
       "\xf2\x0f\xc2\xc1\x02" // cmpsd xmm0, xmm1, 2
       "\x66\x0f\x7e\xc0"     // movd eax, xmm0
       "\x83\xe0\x01");       // and eax, 1
    calculated(e, V_GT, "i64");
    IS(e->code.out,
       "\x48\x39\xc8"   // cmp rax, rcx
       "\x0f\x9f\xc0"   // setg al
       "\x0f\xb6\xc0"); // movzx eax, al
    calculated(e, V_GT, "u64");
    IS(e->code.out,
       "\x48\x39\xc8"   // cmp rax, rcx
       "\x0f\x97\xc0"   // seta al
       "\x0f\xb6\xc0"); // movzx eax, al
    calculated(e, V_GT, "f64");
    IS(e->code.out,
       "\x48\x91"             // xchg rax, rcx
       "\x66\x48\x0f\x6e\xc0" // movq xmm0, rax
       "\x66\x48\x0f\x6e\xc9" // movq xmm1, rcx
       "\xf2\x0f\xc2\xc1\x01" // cmpsd xmm0, xmm1, 1
       "\x66\x0f\x7e\xc0"     // movd eax, xmm0
       "\x83\xe0\x01");       // and eax, 1
    calculated(e, V_GE, "i64");
    IS(e->code.out,
       "\x48\x39\xc8"   // cmp rax, rcx
       "\x0f\x9d\xc0"   // setge al
       "\x0f\xb6\xc0"); // movzx eax, al
    calculated(e, V_GE, "u64");
    IS(e->code.out,
       "\x48\x39\xc8"   // cmp rax, rcx
       "\x0f\x93\xc0"   // setae al
       "\x0f\xb6\xc0"); // movzx eax, al
    calculated(e, V_GE, "f64");
    IS(e->code.out,
       "\x48\x91"             // xchg rax, rcx
       "\x66\x48\x0f\x6e\xc0" // movq xmm0, rax
       "\x66\x48\x0f\x6e\xc9" // movq xmm1, rcx
       "\xf2\x0f\xc2\xc1\x02" // cmpsd xmm0, xmm1, 2
       "\x66\x0f\x7e\xc0"     // movd eax, xmm0
       "\x83\xe0\x01");       // and eax, 1
    calculated(e, V_ADD, "f16");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"     // movq xmm0,rax
       "\x66\x48\x0f\x6e\xc9"     // movq xmm1,rcx
       "\xc4\xe2\x79\x13\xc0"     // vcvtph2ps xmm0,xmm0
       "\xc4\xe2\x79\x13\xc9"     // vcvtph2ps xmm1,xmm1
       "\xf3\x0f\x58\xc1"         // addss xmm0,xmm1
       "\xc4\xe3\x79\x1d\xc0\x00" // vcvtps2ph xmm0,xmm0,0
       "\x66\x0f\xc5\xc0\x00");   // pextrw eax,xmm0,0
    built_in(e, MUL_ADD, "f16");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"     // movq xmm0,rax
       "\xc4\xe2\x79\x13\xc0"     // vcvtph2ps xmm0,xmm0
       "\xc4\xe2\x79\x13\xc9"     // vcvtph2ps xmm1,xmm1
       "\xc4\xe2\x79\x13\xd2"     // vcvtph2ps xmm2,xmm2
       "\xf3\x0f\x5a\xc0"         // cvtss2sd xmm0,xmm0
       "\xf3\x0f\x5a\xc9"         // cvtss2sd xmm1,xmm1
       "\xf3\x0f\x5a\xd2"         // cvtss2sd xmm2,xmm2
       "\xc4\xe2\xf1\xa9\xc2"     // vfmadd213sd xmm0,xmm1,xmm2
       "\x66\x48\x0f\x7e\xc0"     // movq rax,xmm0
       "\xa9\xff\xff\xff\x1f"     // test eax,0x1fffffff
       "\x0f\x95\xc1"             // setne cl
       "\xc1\xe1\x1d"             // shl ecx,29
       "\x48\x25\x00\x00\x00\xe0" // and rax,-536870912
       "\x48\x09\xc8"             // or rax,rcx
       "\x66\x48\x0f\x6e\xc0"     // movq xmm0,rax
       "\xf2\x0f\x5a\xc0"         // cvtsd2ss xmm0,xmm0
       "\xc4\xe3\x79\x1d\xc0\x00" // vcvtps2ph xmm0,xmm0,0
       "\x66\x0f\xc5\xc0\x00");   // pextrw eax,xmm0,0
    converted(e, FITS, "f16", "f32");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0" // movq xmm0,rax
       "\xc4\xe2\x79\x13\xc0" // vcvtph2ps xmm0,xmm0
       "\x66\x0f\x7e\xc0");   // movd eax,xmm0
    converted(e, FITS, "f32", "f16");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"                     // movq xmm0,rax
       "\x48\x0f\xba\xf0\x1f"                     // btr rax,31
       "\x48\xb9\x00\xf0\x7f\x47\x00\x00\x00\x00" // movabs rcx,1199566848
       "\x48\x29\xc8"                             // sub rax,rcx
       "\x48\xb9\x00\x10\x00\x38\x00\x00\x00\x00" // movabs rcx,939528192
       "\x48\x39\xc8"                             // cmp rax,rcx
       "\x0f\x93\xc2"                             // setae dl
       "\x41\x20\xd0"                             // and r8b,dl
       "\xc4\xe3\x79\x1d\xc0\x00"                 // vcvtps2ph xmm0,xmm0,0
       "\x66\x0f\xc5\xc0\x00");                   // pextrw eax,xmm0,0
    converted(e, FITS, "f64", "f16");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"                     // movq xmm0,rax
       "\x48\x0f\xba\xf0\x3f"                     // btr rax,63
       "\x48\xb9\x00\x00\x00\x00\x00\xfe\xef\x40" // movabs rcx,4679237813814689792
       "\x48\x29\xc8"                             // sub rax,rcx
       "\x48\xb9\x00\x00\x00\x00\x00\x02\x00\x3f" // movabs rcx,4539630623412715520
       "\x48\x39\xc8"                             // cmp rax,rcx
       "\x0f\x93\xc2"                             // setae dl
       "\x41\x20\xd0"                             // and r8b,dl
       "\x66\x48\x0f\x7e\xc0"                     // movq rax,xmm0
       "\xa9\xff\xff\xff\x1f"                     // test eax,0x1fffffff
       "\x0f\x95\xc1"                             // setne cl
       "\xc1\xe1\x1d"                             // shl ecx,29
       "\x48\x25\x00\x00\x00\xe0"                 // and rax,-536870912
       "\x48\x09\xc8"                             // or rax,rcx
       "\x66\x48\x0f\x6e\xc0"                     // movq xmm0,rax
       "\xf2\x0f\x5a\xc0"                         // cvtsd2ss xmm0,xmm0
       "\xc4\xe3\x79\x1d\xc0\x00"                 // vcvtps2ph xmm0,xmm0,0
       "\x66\x0f\xc5\xc0\x00");                   // pextrw eax,xmm0,0
    converted(e, FITS, "i64", "f16");
    IS(e->code.out,
       "\x48\x8d\x88\xef\xff\x00\x00" // lea rcx,[rax+65519]
       "\x48\x81\xf9\xde\xff\x01\x00" // cmp rcx,131038
       "\x0f\x96\xc2"                 // setbe dl
       "\x41\x20\xd0"                 // and r8b,dl
       "\xf3\x48\x0f\x2a\xc0"         // cvtsi2ss xmm0,rax
       "\xc4\xe3\x79\x1d\xc0\x00"     // vcvtps2ph xmm0,xmm0,0
       "\x66\x0f\xc5\xc0\x00");       // pextrw eax,xmm0,0
    converted(e, FITS, "u64", "f16");
    IS(e->code.out,
       "\x48\x3d\xef\xff\x00\x00" // cmp rax,65519
       "\x0f\x96\xc2"             // setbe dl
       "\x41\x20\xd0"             // and r8b,dl
       "\xf3\x48\x0f\x2a\xc0"     // cvtsi2ss xmm0,rax
       "\xc4\xe3\x79\x1d\xc0\x00" // vcvtps2ph xmm0,xmm0,0
       "\x66\x0f\xc5\xc0\x00");   // pextrw eax,xmm0,0
    calculated(e, V_EQ, "f32");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0" // movq xmm0, rax
       "\x66\x48\x0f\x6e\xc9" // movq xmm1, rcx
       "\xf3\x0f\xc2\xc1\x00" // cmpss xmm0, xmm1, 0
       "\x66\x0f\x7e\xc0"     // movd eax, xmm0
       "\x83\xe0\x01");       // and eax, 1
    calculated(e, V_NEG, "f32");
    IS(e->code.out,
       "\x48\x0f\xba\xf8\x1f"); // btc rax, 31
    calculated(e, V_NEG, "f64");
    IS(e->code.out,
       "\x48\x0f\xba\xf8\x3f"); // btc rax, 63
    calculated(e, V_ADD, "f32");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"   // movq xmm0, rax
       "\x66\x48\x0f\x6e\xc9"   // movq xmm1, rcx
       "\xf3\x0f\x58\xc1"       // addss xmm0, xmm1
       "\x66\x48\x0f\x7e\xc0"); // movq rax, xmm0
    calculated(e, V_ADD, "f64");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"   // movq xmm0, rax
       "\x66\x48\x0f\x6e\xc9"   // movq xmm1, rcx
       "\xf2\x0f\x58\xc1"       // addsd xmm0, xmm1
       "\x66\x48\x0f\x7e\xc0"); // movq rax, xmm0
    calculated(e, V_SUB, "f32");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"   // movq xmm0, rax
       "\x66\x48\x0f\x6e\xc9"   // movq xmm1, rcx
       "\xf3\x0f\x5c\xc1"       // subss xmm0, xmm1
       "\x66\x48\x0f\x7e\xc0"); // movq rax, xmm0
    calculated(e, V_SUB, "f64");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"   // movq xmm0, rax
       "\x66\x48\x0f\x6e\xc9"   // movq xmm1, rcx
       "\xf2\x0f\x5c\xc1"       // subsd xmm0, xmm1
       "\x66\x48\x0f\x7e\xc0"); // movq rax, xmm0
    calculated(e, V_MUL, "f32");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"   // movq xmm0, rax
       "\x66\x48\x0f\x6e\xc9"   // movq xmm1, rcx
       "\xf3\x0f\x59\xc1"       // mulss xmm0, xmm1
       "\x66\x48\x0f\x7e\xc0"); // movq rax, xmm0
    calculated(e, V_MUL, "f64");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"   // movq xmm0, rax
       "\x66\x48\x0f\x6e\xc9"   // movq xmm1, rcx
       "\xf2\x0f\x59\xc1"       // mulsd xmm0, xmm1
       "\x66\x48\x0f\x7e\xc0"); // movq rax, xmm0
    calculated(e, V_DIV, "f32");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"   // movq xmm0, rax
       "\x66\x48\x0f\x6e\xc9"   // movq xmm1, rcx
       "\xf3\x0f\x5e\xc1"       // divss xmm0, xmm1
       "\x66\x48\x0f\x7e\xc0"); // movq rax, xmm0
    calculated(e, V_DIV, "f64");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"   // movq xmm0, rax
       "\x66\x48\x0f\x6e\xc9"   // movq xmm1, rcx
       "\xf2\x0f\x5e\xc1"       // divsd xmm0, xmm1
       "\x66\x48\x0f\x7e\xc0"); // movq rax, xmm0
}
static void built_ins(X86 *e) {
    built_in(e, WRAP_ADD, "i7");
    IS(e->code.out,
       "\x48\x01\xc8"       // add rax, rcx
       "\x48\xc1\xe0\x39"   // shl rax, 57
       "\x48\xc1\xf8\x39"); // sar rax, 57
    built_in(e, WRAP_SUB, "u64");
    IS(e->code.out,
       "\x48\x29\xc8"); // sub rax, rcx
    built_in(e, WRAP_MUL, "u64");
    IS(e->code.out,
       "\x48\x0f\xaf\xc1"); // imul rax, rcx
    built_in(e, COUNT_ONES, "u64");
    IS(e->code.out,
       "\xf3\x48\x0f\xb8\xc0"); // popcnt rax, rax
    built_in(e, COUNT_ONES, "i7");
    IS(e->code.out,
       "\x48\xc1\xe0\x39"       // shl rax, 57
       "\x48\xc1\xe8\x39"       // shr rax, 57
       "\xf3\x48\x0f\xb8\xc0"); // popcnt rax, rax
    built_in(e, LEADING_ZEROS, "u7");
    IS(e->code.out,
       "\xf3\x48\x0f\xbd\xc0" // lzcnt rax, rax
       "\x83\xe8\x39");       // sub eax, 57
    built_in(e, TRAILING_ZEROS, "u7");
    IS(e->code.out,
       "\x48\x0f\xba\xe8\x07"   // bts rax, 7
       "\xf3\x48\x0f\xbc\xc0"); // tzcnt rax, rax
    built_in(e, TRAILING_ZEROS, "u64");
    IS(e->code.out,
       "\xf3\x48\x0f\xbc\xc0"); // tzcnt rax, rax
    built_in(e, SQUARE_ROOT, "f32");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"   // movq xmm0, rax
       "\xf3\x0f\x51\xc0"       // sqrtss xmm0, xmm0
       "\x66\x48\x0f\x7e\xc0"); // movq rax, xmm0
    built_in(e, FLOOR, "f32");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"     // movq xmm0, rax
       "\x66\x0f\x3a\x0a\xc0\x01" // roundss xmm0, xmm0, 1
       "\x66\x48\x0f\x7e\xc0");   // movq rax, xmm0
    built_in(e, CEIL, "f32");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"     // movq xmm0, rax
       "\x66\x0f\x3a\x0a\xc0\x02" // roundss xmm0, xmm0, 2
       "\x66\x48\x0f\x7e\xc0");   // movq rax, xmm0
    built_in(e, TRUNC, "f32");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"     // movq xmm0, rax
       "\x66\x0f\x3a\x0a\xc0\x03" // roundss xmm0, xmm0, 3
       "\x66\x48\x0f\x7e\xc0");   // movq rax, xmm0
    built_in(e, MUL_ADD, "f32");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"   // movq xmm0, rax
       "\xc4\xe2\x71\xa9\xc2"   // vfmadd213ss xmm0, xmm1, xmm2
       "\x66\x48\x0f\x7e\xc0"); // movq rax, xmm0
    built_in(e, SQUARE_ROOT, "f64");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"   // movq xmm0, rax
       "\xf2\x0f\x51\xc0"       // sqrtsd xmm0, xmm0
       "\x66\x48\x0f\x7e\xc0"); // movq rax, xmm0
    built_in(e, FLOOR, "f64");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"     // movq xmm0, rax
       "\x66\x0f\x3a\x0b\xc0\x01" // roundsd xmm0, xmm0, 1
       "\x66\x48\x0f\x7e\xc0");   // movq rax, xmm0
    built_in(e, CEIL, "f64");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"     // movq xmm0, rax
       "\x66\x0f\x3a\x0b\xc0\x02" // roundsd xmm0, xmm0, 2
       "\x66\x48\x0f\x7e\xc0");   // movq rax, xmm0
    built_in(e, TRUNC, "f64");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"     // movq xmm0, rax
       "\x66\x0f\x3a\x0b\xc0\x03" // roundsd xmm0, xmm0, 3
       "\x66\x48\x0f\x7e\xc0");   // movq rax, xmm0
    built_in(e, MUL_ADD, "f64");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"   // movq xmm0, rax
       "\xc4\xe2\xf1\xa9\xc2"   // vfmadd213sd xmm0, xmm1, xmm2
       "\x66\x48\x0f\x7e\xc0"); // movq rax, xmm0
}
static void conversions(X86 *e) {
    converted(e, WRAPPING, "u64", "i7");
    IS(e->code.out,
       "\x48\xc1\xe0\x39"   // shl rax, 57
       "\x48\xc1\xf8\x39"); // sar rax, 57
    converted(e, FITS, "u64", "char");
    IS(e->code.out,
       "\x48\x3d\xff\xff\x10\x00"     // cmp rax, 0x10ffff
       "\x0f\x96\xc2"                 // setbe dl
       "\x41\x20\xd0"                 // and r8b, dl
       "\x48\x8d\x88\x00\x28\xff\xff" // lea rcx, [rax - 0xd800]
       "\x48\x81\xf9\x00\x08\x00\x00" // cmp rcx, 0x800
       "\x0f\x93\xc2"                 // setae dl
       "\x41\x20\xd0");               // and r8b, dl
    converted(e, FITS, "i64", "u7");
    IS(e->code.out,
       "\x48\x85\xc0"     // test rax, rax
       "\x0f\x99\xc2"     // setns dl
       "\x41\x20\xd0"     // and r8b, dl
       "\x48\x89\xc1"     // mov rcx, rax
       "\x48\xc1\xe0\x39" // shl rax, 57
       "\x48\xc1\xe8\x39" // shr rax, 57
       "\x48\x39\xc8"     // cmp rax, rcx
       "\x0f\x94\xc2"     // sete dl
       "\x41\x20\xd0");   // and r8b, dl
    converted(e, FITS, "i64", "i7");
    IS(e->code.out,
       "\x48\x89\xc1"     // mov rcx, rax
       "\x48\xc1\xe0\x39" // shl rax, 57
       "\x48\xc1\xf8\x39" // sar rax, 57
       "\x48\x39\xc8"     // cmp rax, rcx
       "\x0f\x94\xc2"     // sete dl
       "\x41\x20\xd0");   // and r8b, dl
    converted(e, FITS, "u64", "i64");
    IS(e->code.out,
       "\x48\x85\xc0"   // test rax, rax
       "\x0f\x99\xc2"   // setns dl
       "\x41\x20\xd0"); // and r8b, dl
    converted(e, FITS, "i64", "f32");
    IS(e->code.out,
       "\xf3\x48\x0f\x2a\xc0"   // cvtsi2ss xmm0, rax
       "\x66\x48\x0f\x7e\xc0"); // movq rax, xmm0
    converted(e, FITS, "i64", "f64");
    IS(e->code.out,
       "\xf2\x48\x0f\x2a\xc0"   // cvtsi2sd xmm0, rax
       "\x66\x48\x0f\x7e\xc0"); // movq rax, xmm0
    converted(e, FITS, "u64", "f32");
    IS(e->code.out,
       "\x48\x85\xc0"             // test rax, rax
       "\x0f\x89\x1a\x00\x00\x00" // jns .+32
       "\x48\x89\xc1"             // mov rcx, rax
       "\x83\xe1\x01"             // and ecx, 1
       "\x48\xd1\xe8"             // shr rax
       "\x48\x09\xc8"             // or rax, rcx
       "\xf3\x48\x0f\x2a\xc0"     // cvtsi2ss xmm0, rax
       "\xf3\x0f\x58\xc0"         // addss xmm0, xmm0
       "\xe9\x05\x00\x00\x00"     // jmp .+10
       "\xf3\x48\x0f\x2a\xc0"     // cvtsi2ss xmm0, rax
       "\x66\x48\x0f\x7e\xc0");   // movq rax, xmm0
    converted(e, FITS, "u64", "f64");
    IS(e->code.out,
       "\x48\x85\xc0"             // test rax, rax
       "\x0f\x89\x1a\x00\x00\x00" // jns .+32
       "\x48\x89\xc1"             // mov rcx, rax
       "\x83\xe1\x01"             // and ecx, 1
       "\x48\xd1\xe8"             // shr rax
       "\x48\x09\xc8"             // or rax, rcx
       "\xf2\x48\x0f\x2a\xc0"     // cvtsi2sd xmm0, rax
       "\xf2\x0f\x58\xc0"         // addsd xmm0, xmm0
       "\xe9\x05\x00\x00\x00"     // jmp .+10
       "\xf2\x48\x0f\x2a\xc0"     // cvtsi2sd xmm0, rax
       "\x66\x48\x0f\x7e\xc0");   // movq rax, xmm0
    converted(e, FITS, "f32", "f64");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"   // movq xmm0, rax
       "\xf3\x0f\x5a\xc0"       // cvtss2sd xmm0, xmm0
       "\x66\x48\x0f\x7e\xc0"); // movq rax, xmm0
    converted(e, FITS, "f64", "f32");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"                     // movq xmm0, rax
       "\x48\x0f\xba\xf0\x3f"                     // btr rax, 63
       "\x48\xb9\x00\x00\x00\xf0\xff\xff\xef\x47" // movabs rcx, 0x47effffff0000000
       "\x48\x29\xc8"                             // sub rax, rcx
       "\x48\xb9\x00\x00\x00\x10\x00\x00\x00\x38" // movabs rcx, 0x3800000010000000
       "\x48\x39\xc8"                             // cmp rax, rcx
       "\x0f\x93\xc2"                             // setae dl
       "\x41\x20\xd0"                             // and r8b, dl
       "\xf2\x0f\x5a\xc0"                         // cvtsd2ss xmm0, xmm0
       "\x66\x0f\x7e\xc0");                       // movd eax, xmm0
    converted(e, FITS, "f32", "i64");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"                     // movq xmm0, rax
       "\xf3\x0f\x5a\xc0"                         // cvtss2sd xmm0, xmm0
       "\x48\xb8\x00\x00\x00\x00\x00\x00\xe0\xc3" // movabs rax, 0xc3e0000000000000
       "\x66\x48\x0f\x6e\xc8"                     // movq xmm1, rax
       "\x66\x0f\x2e\xc1"                         // ucomisd xmm0, xmm1
       "\x0f\x93\xc2"                             // setae dl
       "\x41\x20\xd0"                             // and r8b, dl
       "\x48\xb8\x00\x00\x00\x00\x00\x00\xe0\x43" // movabs rax, 0x43e0000000000000
       "\x66\x48\x0f\x6e\xc8"                     // movq xmm1, rax
       "\x66\x0f\x2e\xc1"                         // ucomisd xmm0, xmm1
       "\x0f\x92\xc2"                             // setb dl
       "\x41\x20\xd0"                             // and r8b, dl
       "\xf2\x48\x0f\x2c\xc0");                   // cvttsd2si rax, xmm0
    converted(e, FITS, "f64", "u7");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"                     // movq xmm0, rax
       "\x48\xb8\x00\x00\x00\x00\x00\x00\xf0\xbf" // movabs rax, 0xbff0000000000000
       "\x66\x48\x0f\x6e\xc8"                     // movq xmm1, rax
       "\x66\x0f\x2e\xc1"                         // ucomisd xmm0, xmm1
       "\x0f\x97\xc2"                             // seta dl
       "\x41\x20\xd0"                             // and r8b, dl
       "\x48\xb8\x00\x00\x00\x00\x00\x00\xe0\x43" // movabs rax, 0x43e0000000000000
       "\x66\x48\x0f\x6e\xc8"                     // movq xmm1, rax
       "\x66\x0f\x2e\xc1"                         // ucomisd xmm0, xmm1
       "\x0f\x92\xc2"                             // setb dl
       "\x41\x20\xd0"                             // and r8b, dl
       "\xf2\x48\x0f\x2c\xc0"                     // cvttsd2si rax, xmm0
       "\x48\x89\xc1"                             // mov rcx, rax
       "\x48\xc1\xe0\x39"                         // shl rax, 57
       "\x48\xc1\xe8\x39"                         // shr rax, 57
       "\x48\x39\xc8"                             // cmp rax, rcx
       "\x0f\x94\xc2"                             // sete dl
       "\x41\x20\xd0");                           // and r8b, dl
    converted(e, FITS, "f64", "u64");
    IS(e->code.out,
       "\x66\x48\x0f\x6e\xc0"                     // movq xmm0, rax
       "\x48\xb8\x00\x00\x00\x00\x00\x00\xf0\xbf" // movabs rax, 0xbff0000000000000
       "\x66\x48\x0f\x6e\xc8"                     // movq xmm1, rax
       "\x66\x0f\x2e\xc1"                         // ucomisd xmm0, xmm1
       "\x0f\x97\xc2"                             // seta dl
       "\x41\x20\xd0"                             // and r8b, dl
       "\x48\xb8\x00\x00\x00\x00\x00\x00\xf0\x43" // movabs rax, 0x43f0000000000000
       "\x66\x48\x0f\x6e\xc8"                     // movq xmm1, rax
       "\x66\x0f\x2e\xc1"                         // ucomisd xmm0, xmm1
       "\x0f\x92\xc2"                             // setb dl
       "\x41\x20\xd0"                             // and r8b, dl
       "\x48\xb8\x00\x00\x00\x00\x00\x00\xe0\x43" // movabs rax, 0x43e0000000000000
       "\x66\x48\x0f\x6e\xc8"                     // movq xmm1, rax
       "\x66\x0f\x2e\xc1"                         // ucomisd xmm0, xmm1
       "\x0f\x82\x13\x00\x00\x00"                 // jb .+25
       "\xf2\x0f\x5c\xc1"                         // subsd xmm0, xmm1
       "\xf2\x48\x0f\x2c\xc0"                     // cvttsd2si rax, xmm0
       "\x48\x0f\xba\xe8\x3f"                     // bts rax, 63
       "\xe9\x05\x00\x00\x00"                     // jmp .+10
       "\xf2\x48\x0f\x2c\xc0");                   // cvttsd2si rax, xmm0
}
static void panics(X86 *e) {
    x86_trap(e, &(Instruction){.kind = ASSERT_VALUE}, 0x84, FINISH_PANIC);
    IS(e->code.out,
       "\x0f\x85\x27\x00\x00\x00"     // jne .+45
       "\xb8\x01\x00\x00\x00"         // mov eax, 1
       "\xbf\x02\x00\x00\x00"         // mov edi, 2
       "\x48\x8d\x35\x15\x00\x00\x00" // lea rsi, [rip + 21]
       "\xba\x01\x00\x00\x00"         // mov edx, 1
       "\x0f\x05"                     // syscall
       "\xbf\x65\x00\x00\x00"         // mov edi, 101
       "\xb8\xe7\x00\x00\x00"         // mov eax, 231
       "\x0f\x05"                     // syscall
       "\x0f\x0b"                     // ud2
       "\x0a");                       // .byte 10
}
static void instructions(X86 *e, const Samples *samples) {
    emit(e, &samples->add);
    IS(e->code.out,
       "\x48\xb8\x00\x00\x00\x00\x00\x00\x00\x00" // movabs rax, 0
       "\x48\x89\xc1"                             // mov rcx, rax
       "\x48\xb8\x00\x00\x00\x00\x00\x00\x00\x00" // movabs rax, 0
       "\x48\xba\x00\x04\x00\x00\x00\x00\x00\x00" // movabs rdx, 1024
       "\x48\x0f\xaf\xca"                         // imul rcx, rdx
       "\x48\x01\xc8");                           // add rax, rcx
    emit(e, &samples->subtract);
    IS(e->code.out,
       "\x48\xb8\x00\x00\x00\x00\x00\x00\x00\x00" // movabs rax, 0
       "\x48\x89\xc1"                             // mov rcx, rax
       "\x48\xb8\x00\x00\x00\x00\x00\x00\x00\x00" // movabs rax, 0
       "\x48\xba\x00\x04\x00\x00\x00\x00\x00\x00" // movabs rdx, 1024
       "\x48\x0f\xaf\xca"                         // imul rcx, rdx
       "\x48\x29\xc8");                           // sub rax, rcx
    emit(e, &samples->distance);
    IS(e->code.out,
       "\x48\xb8\x00\x00\x00\x00\x00\x00\x00\x00" // movabs rax, 0
       "\x48\x89\xc1"                             // mov rcx, rax
       "\x48\xb8\x00\x00\x00\x00\x00\x00\x00\x00" // movabs rax, 0
       "\x48\xba\x00\x04\x00\x00\x00\x00\x00\x00" // movabs rdx, 1024
       "\x48\x29\xc8"                             // sub rax, rcx
       "\x48\x89\xd1"                             // mov rcx, rdx
       "\x48\x99"                                 // cqo
       "\x48\xf7\xf9");                           // idiv rcx
    emit(e, &samples->first_of_two);
    IS(e->code.out,
       "\x0f\xb6\x85\x01\xf0\xff\xff"             // movzx eax, byte ptr [rbp - 4095]
       "\x48\xb9\x02\x00\x00\x00\x00\x00\x00\x00" // movabs rcx, 2
       "\x48\x39\xc8"                             // cmp rax, rcx
       "\x0f\x94\xc0"                             // sete al
       "\x0f\xb6\xc0");                           // movzx eax, al
    emit(e, &samples->last_of_two);
    IS(e->code.out,
       "\x0f\xb6\x85\x01\xf0\xff\xff"             // movzx eax, byte ptr [rbp - 4095]
       "\x48\xb9\x02\x00\x00\x00\x00\x00\x00\x00" // movabs rcx, 2
       "\x48\x39\xc8"                             // cmp rax, rcx
       "\x0f\x95\xc0"                             // setne al
       "\x0f\xb6\xc0");                           // movzx eax, al
    emit(e, &samples->first_of_many);
    IS(e->code.out,
       "\x0f\xb6\x85\x01\xf0\xff\xff"             // movzx eax, byte ptr [rbp - 4095]
       "\x48\xb9\x02\x00\x00\x00\x00\x00\x00\x00" // movabs rcx, 2
       "\x48\x29\xc8"                             // sub rax, rcx
       "\xb9\x41\x00\x00\x00"                     // mov ecx, 65
       "\x48\x39\xc8"                             // cmp rax, rcx
       "\x48\x0f\x43\xc1"                         // cmovae rax, rcx
       "\xb9\x01\x00\x00\x00"                     // mov ecx, 1
       "\x48\x01\xc8"                             // add rax, rcx
       "\xb9\x42\x00\x00\x00"                     // mov ecx, 66
       "\x48\x89\xc2"                             // mov rdx, rax
       "\x48\x29\xca"                             // sub rdx, rcx
       "\x48\x0f\x43\xc2");                       // cmovae rax, rdx
    emit(e, &samples->upcast);
    IS(e->code.out,
       "\x48\x8b\x85\x01\xf0\xff\xff"   // mov rax, qword ptr [rbp - 4095]
       "\x48\x8b\x85\x09\xf0\xff\xff"   // mov rax, qword ptr [rbp - 4087]
       "\x48\x03\x80\x28\x00\x00\x00"); // add rax, [rax + 40]
    emit(e, &samples->address);
    IS(e->code.out,
       "\x48\x8d\x85\x01\xf0\xff\xff"); // lea rax, [rbp - 4095]
    emit(e, &samples->copy);
    IS(e->code.out,
       "\x48\x8d\xb5\x01\xf0\xff\xff" // lea rsi, [rbp - 4095]
       "\x48\x8d\xbd\x00\xf0\xff\xff" // lea rdi, [rbp - 4096]
       "\xb9\x00\x04\x00\x00"         // mov ecx, 1024
       "\xf3\xa4");                   // rep movsb
    emit(e, &samples->same_text);
    IS(e->code.out,
       "\x48\x8b\xb5\x01\xf0\xff\xff" // mov rsi, qword ptr [rbp - 4095]
       "\x48\x8b\x8d\x09\xf0\xff\xff" // mov rcx, qword ptr [rbp - 4087]
       "\x48\x8b\xbd\x00\xf0\xff\xff" // mov rdi, qword ptr [rbp - 4096]
       "\x48\x3b\x8d\x08\xf0\xff\xff" // cmp rcx, qword ptr [rbp - 4088]
       "\x75\x02"                     // jne .+4
       "\xf3\xa6"                     // repe cmpsb
       "\x0f\x94\xc0"                 // sete al
       "\x0f\xb6\xc0");               // movzx eax, al
    emit(e, &samples->select);
    IS(e->code.out,
       "\x48\x8b\x85\x01\xf0\xff\xff"             // mov rax, qword ptr [rbp - 4095]
       "\x48\x85\xc0"                             // test rax, rax
       "\x0f\x84\x00\x00\x00\x00"                 // je target
       "\x48\xb9\x05\x00\x00\x00\x00\x00\x00\x00" // movabs rcx, 5
       "\x48\x39\xc8"                             // cmp rax, rcx
       "\x0f\x84\x00\x00\x00\x00"                 // je target
       "\xe9\x00\x00\x00\x00");                   // jmp target
    emit(e, &samples->external);
    IS(e->code.out,
       "\x48\x81\xec\x20\x00\x00\x00"             // sub rsp, 32
       "\x85\x04\x24"                             // test dword ptr [rsp],eax
       "\x48\xb8\x00\x00\x00\x00\x00\x00\x00\x00" // movabs rax,0
       "\x48\x89\x44\x24\x08"                     // mov qword ptr [rsp + 8], rax
       "\x48\xb8\x07\x00\x00\x00\x00\x00\x00\x00" // movabs rax,7
       "\x48\x89\x44\x24\x10"                     // mov qword ptr [rsp + 16], rax
       "\xf3\x0f\x7e\x44\x24\x08"                 // movq xmm0, qword ptr [rsp + 8]
       "\x48\x8b\x7c\x24\x10"                     // mov rdi, qword ptr [rsp + 16]
       "\xe8\x00\x00\x00\x00"                     // call callee
       "\x48\x81\xc4\x20\x00\x00\x00"             // add rsp, 32
       "\xe9\x00\x00\x00\x00");                   // jmp target
    const CRegister regs[] = {{.index = 1, .kind = C_FLOAT, .width = 4, .offset = 8},
                              {.index = 3, .kind = C_INTEGER, .width = 8, .offset = 16}};
    static const unsigned mapped[] = {7, 6, 2, 8};
    transfer_registers(e, mapped, regs, 2, TO_REGISTERS);
    IS(e->code.out,
       "\xf3\x0f\x7e\x4c\x24\x08" // movq xmm1, qword ptr [rsp + 8]
       "\x4c\x8b\x44\x24\x10");   // mov r8, qword ptr [rsp + 16]
    transfer_registers(e, mapped, regs, 2, FROM_REGISTERS);
    IS(e->code.out,
       "\x66\x0f\xd6\x4c\x24\x08" // movq qword ptr [rsp + 8], xmm1
       "\x4c\x89\x44\x24\x10");   // mov qword ptr [rsp + 16], r8
    emit(e, &samples->method);
    IS(e->code.out,
       "\x50"                         // push rax
       "\x48\x8b\x85\x01\xf0\xff\xff" // mov rax, qword ptr [rbp - 4095]
       "\x50"                         // push rax
       "\x48\x8b\x85\x09\xf0\xff\xff" // mov rax, qword ptr [rbp - 4087]
       "\x48\x03\x80\x28\x00\x00\x00" // add rax, [rax + 40]
       "\xff\xd0"                     // call rax
       "\x48\x81\xc4\x10\x00\x00\x00" // add rsp, 16
       "\xe9\x00\x00\x00\x00");       // jmp target
}
static void jumps(X86 *e) {
    size_t blocks[3] = {0};
    const BasicBlock first = {.id = 0}, second = {.id = 1}, third = {.id = 2};
    e->code.blocks = blocks;
    e->fixups = NULL;
    BYTES(e->code.out, "\xc3");
    jump(e, &second);
    begin_block(e, &first);
    jump(e, &second);
    begin_block(e, &second);
    jump(e, &third);
    begin_block(e, &third);
    // One to the second stays, as the first lies between, and both blocks after it are empty.
    assert(blocks[0] == 6);
    assert(blocks[1] == 6);
    assert(blocks[2] == 6);
    assert(e->fixups->at == 2);
    assert(e->fixups->destination == &blocks[1]);
    assert(!e->fixups->next);
    IS(e->code.out,
       "\xc3"                   // ret
       "\xe9\x00\x00\x00\x00"); // jmp second
    e->code.blocks = NULL;
    e->fixups = NULL;
}
static void starts(X86 *e) {
    check_processor(e->code.out);
    IS(e->code.out,
       "\x31\xc0"                 // xor eax,eax
       "\x31\xc9"                 // xor ecx,ecx
       "\x0f\xa2"                 // cpuid
       "\x83\xf8\x07"             // cmp eax,7
       "\x72\x4a"                 // jb done
       "\xb8\x01\x00\x00\x00"     // mov eax,1
       "\x31\xc9"                 // xor ecx,ecx
       "\x0f\xa2"                 // cpuid
       "\x81\xe1\x03\x32\xd8\x3a" // and ecx,0x3ad83203
       "\x81\xf9\x03\x32\xd8\x3a" // cmp ecx,0x3ad83203
       "\x75\x33"                 // jne done
       "\xb8\x07\x00\x00\x00"     // mov eax,7
       "\x31\xc9"                 // xor ecx,ecx
       "\x0f\xa2"                 // cpuid
       "\x81\xe3\x28\x01\x00\x00" // and ebx,0x128
       "\x81\xfb\x28\x01\x00\x00" // cmp ebx,0x128
       "\x75\x1c"                 // jne done
       "\xb8\x01\x00\x00\x80"     // mov eax,0x80000001
       "\x31\xc9"                 // xor ecx,ecx
       "\x0f\xa2"                 // cpuid
       "\x83\xe1\x21"             // and ecx,0x21
       "\x83\xf9\x21"             // cmp ecx,0x21
       "\x75\x0b"                 // jne done
       "\x31\xc9"                 // xor ecx,ecx
       "\x0f\x01\xd0"             // xgetbv
       "\x83\xe0\x06"             // and eax,6
       "\x83\xf8\x06");           // cmp eax,6
    move_data(e->code.out);
    IS(e->code.out,
       "\x4d\x89\xc2"         // mov r10,r8
       "\x4d\x2b\x10"         // sub r10,[r8]
       "\x49\x8b\x78\x08"     // mov rdi,[r8+8]
       "\x4c\x01\xd7"         // add rdi,r10
       "\x49\x8b\x70\x10"     // mov rsi,[r8+16]
       "\xba\x03\x00\x00\x00" // mov edx,3
       "\xb8\x0a\x00\x00\x00" // mov eax,10
       "\x0f\x05"             // syscall
       "\x48\x85\xc0"         // test rax,rax
       "\x75\x4d"             // jnz failed
       "\x49\x8b\x48\x18"     // mov rcx,[r8+24]
       "\x49\x83\xc0\x20"     // add r8,32
       "\x49\x8b\x10"         // mov rdx,[r8]
       "\x49\x83\xc0\x08"     // add r8,8
       "\xf6\xc2\x01"         // test dl,1
       "\x75\x0d"             // jnz bitmap
       "\x49\x8d\x04\x12"     // lea rax,[r10+rdx]
       "\x4c\x01\x10"         // add [rax],r10
       "\x48\x83\xc0\x08"     // add rax,8
       "\xeb\x18"             // jmp next
       "\x48\xd1\xea"         // shr rdx,1
       "\xbb\x3f\x00\x00\x00" // mov ebx,63
       "\x48\xd1\xea"         // shr rdx,1
       "\x73\x03"             // jnc skip
       "\x4c\x01\x10"         // add [rax],r10
       "\x48\x83\xc0\x08"     // add rax,8
       "\xff\xcb"             // dec ebx
       "\x75\xf0"             // jnz bit
       "\x48\xff\xc9"         // dec rcx
       "\x75\xca"             // jnz relocation
       "\xba\x01\x00\x00\x00" // mov edx,1
       "\xb8\x0a\x00\x00\x00" // mov eax,10
       "\x0f\x05"             // syscall
       "\x48\x85\xc0");       // test rax,rax
    body_of(e, SIGNAL_RETURN);
    IS(e->code.out,
       "\x48\x8d\x05\x01\x00\x00\x00" // lea rax,[rip+1]
       "\xc3"                         // ret
       "\xb8\x0f\x00\x00\x00"         // mov eax,15
       "\x0f\x05"                     // syscall
       "\x0f\x0b");                   // ud2
    body_of(e, FAULT_ENTRY);
    IS(e->code.out,
       "\x48\x8d\x05\x01\x00\x00\x00" // lea rax,[rip+1]
       "\xc3"                         // ret
       "\x55"                         // push rbp
       "\x48\x89\xe5"                 // mov rbp,rsp
       "\x52"                         // push rdx
       "\x56"                         // push rsi
       "\xe8\x00\x00\x00\x00"         // call runtime
       "\xc9"                         // leave
       "\xc3");                       // ret
    body_of(e, ATOMIC_LOAD);
    IS(e->code.out,
       "\x48\x8b\x44\x24\x08" // mov rax, [rsp + 8]
       "\x48\x8b\x00"         // mov rax, [rax]
       "\xc3");               // ret
    body_of(e, ATOMIC_LOAD_POINTER);
    IS(e->code.out,
       "\x48\x8b\x44\x24\x10" // mov rax, [rsp + 16]
       "\x48\x8b\x00"         // mov rax, [rax]
       "\x48\x8b\x54\x24\x08" // mov rdx, [rsp + 8]
       "\x48\x89\x02"         // mov [rdx], rax
       "\xc3");               // ret
    body_of(e, ATOMIC_STORE_POINTER);
    IS(e->code.out,
       "\x48\x8b\x54\x24\x08" // mov rdx, [rsp + 8]
       "\x48\x8b\x44\x24\x10" // mov rax, [rsp + 16]
       "\x48\x8b\x00"         // mov rax, [rax]
       "\x48\x87\x02"         // xchg [rdx], rax
       "\xc3");               // ret
    body_of(e, ATOMIC_SWAP);
    IS(e->code.out,
       "\x48\x8b\x54\x24\x08" // mov rdx, [rsp + 8]
       "\x48\x8b\x44\x24\x10" // mov rax, [rsp + 16]
       "\x48\x87\x02"         // xchg [rdx], rax
       "\xc3");               // ret
    body_of(e, ATOMIC_COMPARE_SWAP);
    IS(e->code.out,
       "\x48\x8b\x54\x24\x08" // mov rdx, [rsp + 8]
       "\x48\x8b\x44\x24\x10" // mov rax, [rsp + 16]
       "\x48\x8b\x4c\x24\x18" // mov rcx, [rsp + 24]
       "\xf0\x48\x0f\xb1\x0a" // lock cmpxchg [rdx], rcx
       "\xc3");               // ret
    body_of(e, SYSCALL);
    IS(e->code.out,
       "\x48\x8b\x44\x24\x08" // mov rax, [rsp + 8]
       "\x48\x8b\x7c\x24\x10" // mov rdi, [rsp + 16]
       "\x48\x8b\x74\x24\x18" // mov rsi, [rsp + 24]
       "\x48\x8b\x54\x24\x20" // mov rdx, [rsp + 32]
       "\x4c\x8b\x54\x24\x28" // mov r10, [rsp + 40]
       "\x4c\x8b\x44\x24\x30" // mov r8, [rsp + 48]
       "\x4c\x8b\x4c\x24\x38" // mov r9, [rsp + 56]
       "\x0f\x05"             // syscall
       "\xc3");               // ret
    body_of(e, CLONE);
    IS(e->code.out,
       "\x48\x8b\x44\x24\x08" // mov rax, [rsp + 8]
       "\x48\x8b\x7c\x24\x10" // mov rdi, [rsp + 16]
       "\x48\x8b\x74\x24\x18" // mov rsi, [rsp + 24]
       "\x48\x8b\x54\x24\x20" // mov rdx, [rsp + 32]
       "\x4c\x8b\x54\x24\x28" // mov r10, [rsp + 40]
       "\x4c\x8b\x44\x24\x30" // mov r8, [rsp + 48]
       "\x4c\x8b\x4c\x24\x38" // mov r9, [rsp + 56]
       "\x0f\x05"             // syscall
       "\x48\x85\xc0"         // test rax, rax
       "\x74\x01"             // je .+3
       "\xc3"                 // ret
       "\x31\xed"             // xor ebp, ebp
       "\xe8\x00\x00\x00\x00" // call runtime
       "\x31\xff"             // xor edi, edi
       "\xb8\x3c\x00\x00\x00" // mov eax, 60
       "\x0f\x05"             // syscall
       "\x0f\x0b");           // ud2
    body_of(e, HEAP_FREE);
    IS(e->code.out,
       "\x55"                         // push rbp
       "\x48\x89\xe5"                 // mov rbp, rsp
       "\x4c\x8d\x5d\x08"             // lea r11, [rbp + 8]
       "\x41\xff\x73\x08"             // push qword ptr [r11 + 8]
       "\x48\x8d\x05\x00\x00\x00\x00" // lea rax, [rip + state]
       "\x48\x83\xc0\x60"             // add rax, 96
       "\x50"                         // push rax
       "\xe8\x00\x00\x00\x00"         // call runtime
       "\xc9"                         // leave
       "\xc3");                       // ret
    const Function text = {.intrinsic = PANIC_TEXT};
    write_text(e, &text);
    IS(e->code.out,
       "\x48\x8b\x44\x24\x08" // mov rax, [rsp + 8]
       "\x48\x8b\x30"         // mov rsi, [rax]
       "\x48\x8b\x50\x08"     // mov rdx, [rax + 8]
       "\xbf\x02\x00\x00\x00" // mov edi, 2
       "\xb8\x01\x00\x00\x00" // mov eax, 1
       "\x0f\x05"             // syscall
       "\xc3");               // ret
    jumped(e, 0);
    IS(e->code.out,
       "\xe9\xfb\xff\xff\xff"); // jmp .
    jumped(e, 1024);
    IS(e->code.out,
       "\xe9\xfb\x03\x00\x00"); // jmp .+1024
}
void hold_x86(Buffer *code, const Function *function, const Samples *samples) {
    size_t entry = 0;
    const Link link = {.checked = checked_with(code->arena, linux_x86, NULL)};
    X86 e = {.code = {.out = code,
                      .link = &link,
                      .entries = &entry,
                      .function = function,
                      .message = {.arena = code->arena}}};
    places(&e);
    stack(&e);
    operators(&e);
    built_ins(&e);
    conversions(&e);
    panics(&e);
    instructions(&e, samples);
    jumps(&e);
    starts(&e);
}
