// What Memcheck tells of: each branch and each address that comes of bytes marked as undefined.
#include <stddef.h>
#include <valgrind/memcheck.h>

void mark_secret(const void *bytes, size_t len) { VALGRIND_MAKE_MEM_UNDEFINED(bytes, len); }

void mark_public(const void *bytes, size_t len) { VALGRIND_MAKE_MEM_DEFINED(bytes, len); }

int is_watched(void) { return RUNNING_ON_VALGRIND; }
