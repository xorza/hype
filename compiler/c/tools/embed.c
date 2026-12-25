#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

static bool embed(FILE *out, const char *path, int index) {
    if (strspn(path, "abcdefghijklmnopqrstuvwxyz0123456789_./") != strlen(path)) {
        return false;
    }
    FILE *in = fopen(path, "rb");
    if (!in) {
        return false;
    }
    bool ok = fprintf(out, "static const unsigned char data_%d[]={\n", index) >= 0;
    size_t col = 0;
    uint32_t length = 0;
    for (int c = fgetc(in); ok && c != EOF; c = fgetc(in)) {
        if (length == UINT32_MAX) {
            ok = false;
            break;
        }
        ++length;
        ok = fprintf(out, "%d,", c) >= 0;
        if (++col == 24 && ok) {
            ok = fputc('\n', out) != EOF;
            col = 0;
        }
    }
    if (ferror(in)) {
        ok = false;
    }
    return fclose(in) == 0 && ok && fputs("0};\n", out) != EOF;
}

int main(int argc, char **argv) {
    if (argc < 3) {
        return 1;
    }
    FILE *out = fopen(argv[1], "wb");
    if (!out) {
        return 1;
    }
    bool ok = true;
    for (int i = 2; i < argc && ok; i++) {
        ok = embed(out, argv[i], i);
    }
    if (ok) {
        ok = fputs("static const CoreFile files[]={\n", out) != EOF;
    }
    for (int i = 2; i < argc && ok; i++) {
        ok = fprintf(out, "{\"%s\",{(const char *)data_%d,sizeof data_%d-1}},\n", argv[i], i, i) >=
             0;
    }
    if (ok) {
        ok = fputs("};\n", out) != EOF;
    }
    return fclose(out) == 0 && ok ? 0 : 1;
}
