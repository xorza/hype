#include <stdbool.h>
#include <stdint.h>
#include <stdio.h>
#include <string.h>

static bool embed(FILE *out, const char *path, int index) {
    if (strspn(path, "abcdefghijklmnopqrstuvwxyz0123456789_./") != strlen(path)) {
        (void)fprintf(stderr, "%s: a name is of small letters, digits, `_`, `.` and `/`\n", path);
        return false;
    }
    FILE *in = fopen(path, "rb");
    if (!in) {
        perror(path);
        return false;
    }
    bool ok = fprintf(out, "static const unsigned char data_%d[]={\n", index) >= 0;
    size_t col = 0;
    uint32_t length = 0;
    for (int c = fgetc(in); ok && c != EOF; c = fgetc(in)) {
        if (length == UINT32_MAX) {
            (void)fprintf(stderr, "%s: the file is 4 GiB or larger\n", path);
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
        perror(path);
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
        perror(argv[1]);
        return 1;
    }
    bool ok = true;
    for (int i = 2; i < argc && ok; i++) {
        ok = embed(out, argv[i], i);
    }
    if (ok) {
        ok = fputs("static const LibraryFile library_files[]={\n", out) != EOF;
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
