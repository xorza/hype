#include "text.h"
#include <stdlib.h>
#include <string.h>
char *copy_text(Arena *arena, Text text) {
    char *data = NEW(arena, char, text.length + 1);
    if (text.length) {
        memcpy(data, text.data, text.length);
    }
    data[text.length] = 0;
    return data;
}
bool equals(Text text, const char *string) {
    return text.length == strlen(string) &&
           (text.length == 0 || memcmp(text.data, string, text.length) == 0);
}
static unsigned trailing(unsigned char first) {
    if (first < 128) {
        return 0;
    }
    if (first < 194 || first > 244) {
        return 4;
    }
    if (first < 224) {
        return 1;
    }
    return first < 240 ? 2 : 3;
}

bool utf8_valid(Text text) {
    for (size_t i = 0; i < text.length;) {
        const unsigned char c = (unsigned char)text.data[i++];
        const unsigned n = trailing(c);
        if (n == 0) {
            continue;
        }
        if (n == 4 || text.length - i < n) {
            return false;
        }
        const unsigned char d = (unsigned char)text.data[i];
        if ((c == 224 && d < 160) || (c == 237 && d >= 160) || (c == 240 && d < 144) ||
            (c == 244 && d >= 144)) {
            return false;
        }
        for (unsigned j = 0; j < n; j++) {
            if (((unsigned char)text.data[i++] & 192U) != 128) {
                return false;
            }
        }
    }
    return true;
}

uint32_t scalar(const char *input, size_t *offset) {
    const unsigned char c = (unsigned char)input[(*offset)++];
    if (c < 128) {
        return c;
    }
    const unsigned n = trailing(c);
    uint32_t value = c & (63U >> n);
    for (unsigned j = 0; j < n; j++) {
        value = value * 64 + ((unsigned char)input[(*offset)++] & 63U);
    }
    return value;
}

// Unicode White_Space, as in core.character.
bool white_space(uint32_t ch) {
    return (ch >= '\t' && ch <= '\r') || ch == ' ' || ch == 0x85 || ch == 0xa0 || ch == 0x1680 ||
           (ch >= 0x2000 && ch <= 0x200a) || ch == 0x2028 || ch == 0x2029 || ch == 0x202f ||
           ch == 0x205f || ch == 0x3000;
}
bool direction(uint32_t code) {
    return (code >= 0x202a && code <= 0x202e) || (code >= 0x2066 && code <= 0x2069);
}
bool hidden(uint32_t code) {
    return code < 32 || (code >= 127 && code < 160) || code == 0xfeff || direction(code);
}

static char *extend(Buffer *out, size_t n) {
    if (n > SIZE_MAX - out->length) {
        longjmp(*out->arena->exhausted, 1);
    }
    const size_t end = out->length + n;
    if (end > out->capacity) {
        size_t cap = out->capacity ? out->capacity : 32;
        while (cap < end && cap <= SIZE_MAX / 2) {
            cap *= 2;
        }
        if (cap < end) {
            cap = end;
        }
        char *data = NEW(out->arena, char, cap);
        if (out->length) {
            memcpy(data, out->data, out->length);
        }
        out->data = data;
        out->capacity = cap;
    }
    char *start = out->data + out->length;
    out->length = end;
    return start;
}
void append(Buffer *out, Text text) {
    if (text.length) {
        memcpy(extend(out, text.length), text.data, text.length);
    }
}
void write_scalar(Buffer *out, uint32_t code) {
    if (code < 128) {
        repeat(out, (char)code, 1);
        return;
    }
    const unsigned extra = code < 0x800 ? 1 : code < 0x10000 ? 2 : 3;
    char bytes[4];
    for (unsigned i = extra; i; i--) {
        bytes[i] = (char)(0x80U | (code & 63U));
        code >>= 6U;
    }
    bytes[0] = (char)((0xffU << (7 - extra)) | code);
    append(out, (Text){bytes, extra + 1});
}
void write_string(Buffer *out, const char *string) {
    append(out, (Text){string, strlen(string)});
}
static int by_bytes(const void *left, const void *right) {
    const Buffer *a = left, *b = right;
    const size_t shared = a->length < b->length ? a->length : b->length;
    const int order = shared ? memcmp(a->data, b->data, shared) : 0;
    return order ? order : (a->length > b->length) - (a->length < b->length);
}
void append_sorted(Buffer *out, Buffer *texts, size_t count) {
    qsort(texts, count, sizeof *texts, by_bytes);
    for (size_t i = 0; i < count; ++i) {
        append(out, (Text){texts[i].data, texts[i].length});
    }
}
void repeat(Buffer *out, int byte, size_t count) {
    if (count) {
        memset(extend(out, count), byte, count);
    }
}
bool decimal_value(const char *word, uint64_t *result) {
    if (*word == '+') {
        ++word;
    }
    if (!*word) {
        return false;
    }
    uint64_t n = 0;
    for (; *word; ++word) {
        if (*word < '0' || *word > '9') {
            return false;
        }
        const unsigned digit = (unsigned)(*word - '0');
        if (n > (UINT64_MAX - digit) / 10U) {
            return false;
        }
        n = n * 10U + digit;
    }
    *result = n;
    return true;
}
void decimal(Buffer *out, size_t value) {
    char digits[3 * sizeof(size_t)];
    size_t i = sizeof digits;
    do {
        digits[--i] = (char)('0' + value % 10);
        value /= 10;
    } while (value);
    append(out, (Text){digits + i, sizeof digits - i});
}
const char *numeral(Arena *arena, size_t value) {
    Buffer out = {.arena = arena};
    decimal(&out, value);
    repeat(&out, 0, 1);
    return out.data;
}
void hex_code(Buffer *out, uint32_t code) {
    const size_t count = code < 0x10000 ? 4 : code < 0x100000 ? 5 : 6;
    char *digits = extend(out, count);
    for (size_t i = count; i > 0; --i) {
        digits[i - 1] = "0123456789ABCDEF"[code % 16];
        code /= 16;
    }
}

static size_t readable_width(Text text, size_t at) {
    const size_t size = 1U + trailing((unsigned char)text.data[at]);
    return size <= text.length - at && utf8_valid((Text){text.data + at, size}) ? size : 0;
}

void append_readable(Buffer *out, Text text) {
    size_t start = 0;
    for (size_t pos = 0; pos < text.length;) {
        const size_t width = readable_width(text, pos);
        if (width) {
            pos += width;
        } else {
            append(out, (Text){text.data + start, pos - start});
            write_scalar(out, 0xfffd);
            start = ++pos;
        }
    }
    if (start < text.length) {
        append(out, (Text){text.data + start, text.length - start});
    }
}

void append_visible(Buffer *out, Text text, const char *tab) {
    for (size_t pos = 0; pos < text.length;) {
        const size_t start = pos;
        if (!readable_width(text, pos)) {
            write_scalar(out, 0xfffd);
            ++pos;
            continue;
        }
        const uint32_t code = scalar(text.data, &pos);
        if (code == '\t' && tab) {
            write_string(out, tab);
        } else if (hidden(code)) {
            write_string(out, "\\u{");
            hex_code(out, code);
            write_string(out, "}");
        } else {
            append(out, (Text){text.data + start, pos - start});
        }
    }
}

const char *combine(Arena *arena, const char *a, const char *b, const char *c) {
    const size_t first = strlen(a), second = strlen(b), last = strlen(c) + 1;
    if (second > SIZE_MAX - first || last > SIZE_MAX - first - second) {
        longjmp(*arena->exhausted, 1);
    }
    const size_t size = first + second + last;
    Buffer joined = {.arena = arena, .data = NEW(arena, char, size), .capacity = size};
    append(&joined, (Text){a, first});
    append(&joined, (Text){b, second});
    append(&joined, (Text){c, last});
    return joined.data;
}
