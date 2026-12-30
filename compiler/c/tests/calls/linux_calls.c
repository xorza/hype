#include "base/bytes.h"
#include "calls.h"

static uint64_t linux_open(System *io, const char *path, uint64_t flags, uint64_t mode) {
    const uint64_t folder = io->program->target.arch == ARCH_AARCH64 ? 0x4000U : 0x10000U;
    flags &= ~UINT64_C(0x80000);
    if (flags == 0x200000U) {
        return inspect_path(io, path);
    }
    if (flags == folder) {
        return read_folder(io, path);
    }
    return posix_open(io, path, flags, mode);
}
static void statx(System *io, const char *path, Word dest) {
    HostInfo info = {0};
    if (path_info(io, path, &info)) {
        unsigned char bytes[256] = {0};
        write_bits(bytes + 28, 2, (uint64_t)info.mode);
        write_bits(bytes + 40, 8, info.size);
        write_bits(bytes + 112, 8, (uint64_t)info.modified.seconds);
        write_bits(bytes + 120, 4, info.modified.ns);
        fill_bytes(io, dest, (Text){.data = (const char *)bytes, .length = sizeof(bytes)});
    }
}
static uint64_t fd_path(System *io, const char *path, Word dest, uint64_t length) {
    static const char prefix[] = "/proc/self/fd/";
    if (refused(io)) {
        return 0;
    }
    if (strncmp(path, prefix, sizeof(prefix) - 1) != 0) {
        return fail_call(io, IO_INVALID);
    }
    const char *digits = path + sizeof(prefix) - 1;
    if (!*digits) {
        return fail_call(io, IO_INVALID);
    }
    uint64_t file = 0;
    for (const char *p = digits; *p; p++) {
        if (*p < '0' || *p > '9') {
            return fail_call(io, IO_INVALID);
        }
        const unsigned digit = (unsigned)(*p - '0');
        if (file > (UINT64_MAX - digit) / 10) {
            return fail_call(io, IO_INVALID);
        }
        file = file * 10 + digit;
    }
    const char *real = real_path(io, inspected_path(io, file));
    if (!real) {
        return 0;
    }
    const char *out = to_posix(&io->scratch, real);
    const size_t size = strlen(out);
    const size_t bytes = size < length ? size : (size_t)length;
    fill_bytes(io, dest, (Text){.data = out, .length = bytes});
    return bytes;
}
static uint64_t entries(System *io, uint64_t file, Word dest, uint64_t length) {
    OpenFolder *folder = opened_folder(io, file);
    if (!folder) {
        return 0;
    }
    Buffer out = {.arena = &io->scratch};
    while (folder->next < folder->entries.count) {
        const char *name = folder->entries.names[folder->next].text;
        const size_t bytes = strlen(name);
        const size_t size = (19 + bytes + 1 + 7) & ~(size_t)7;
        if (size > length - out.length) {
            break;
        }
        if (size > UINT16_MAX) {
            return fail_call(io, IO_INVALID);
        }
        const size_t offset = out.length;
        repeat(&out, 0, size);
        write_bits((unsigned char *)out.data + offset + 16, 2, size);
        memcpy(out.data + offset + 19, name, bytes);
        folder->next++;
    }
    if (out.length) {
        fill_bytes(io, dest, (Text){.data = out.data, .length = out.length});
    } else if (folder->next < folder->entries.count) {
        fail_call(io, IO_INVALID);
    }
    return out.length;
}
static void linux_clock(System *io, uint64_t clock, Word dest) {
    if (clock == 0) {
        fill_time(io, dest, wall_clock());
    } else if (clock == 1 || clock == 2) {
        const uint64_t ns = clock == 1 ? elapsed_ns(io) : host_times().processor_ns;
        fill_time(
            io, dest,
            (UnixTime){.seconds = (int64_t)(ns / 1000000000U), .ns = (uint32_t)(ns % 1000000000U)});
    } else {
        fail_call(io, IO_INVALID);
    }
}
static const char *path_at(System *io, const Word *args) {
    if (number(io, args[0]) != UINT64_MAX - 99U) {
        fail_call(io, IO_BAD_FILE);
    }
    return posix_path(io, args[1]);
}
bool linux_call(System *io, const Word *args, Word *result) {
    if (args->address) {
        storage_error(io->storage, POINTER_AS_NUMBER);
        return false;
    }
    const bool arm = io->program->target.arch == ARCH_AARCH64;
    const uint64_t call = args->bits;
    const Word *a = args + 1;
    if (call == (arm ? 63U : 0U)) {
        result->bits = read_file(io, a);
    } else if (call == (arm ? 64U : 1U)) {
        result->bits = write_bytes(io, a);
    } else if (call == (arm ? 57U : 3U)) {
        close_file(io, number(io, a[0]));
    } else if (call == (arm ? 113U : 228U)) {
        linux_clock(io, number(io, a[0]), a[1]);
    } else if (call == (arm ? 61U : 217U)) {
        result->bits = entries(io, number(io, a[0]), a[1], number(io, a[2]));
    } else if (call == (arm ? 56U : 257U)) {
        const uint64_t flags = number(io, a[2]), mode = number(io, a[3]);
        result->bits = linux_open(io, path_at(io, a), flags, mode);
    } else if (call == (arm ? 34U : 258U)) {
        change_path(io, path_at(io, a), MAKE_DIRECTORY);
    } else if (call == (arm ? 35U : 263U)) {
        if (number(io, a[2])) {
            return false;
        }
        change_path(io, path_at(io, a), DELETE_FILE);
    } else if (call == (arm ? 291U : 332U)) {
        // `AT_EMPTY_PATH`, of a file that `real_path` holds open.
        const bool is_open = number(io, a[2]) & 0x1000U;
        const char *path = is_open ? inspected_path(io, number(io, a[0])) : path_at(io, a);
        statx(io, path, a[4]);
    } else if (call == (arm ? 78U : 267U)) {
        result->bits = fd_path(io, path_at(io, a), a[2], number(io, a[3]));
    } else {
        return false;
    }
    if (io->error) {
        result->bits = 0 - (uint64_t)io->error;
    }
    return true;
}
