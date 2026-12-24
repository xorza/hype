#include <stdbool.h>
#include <stdio.h>
#include <stdlib.h>
#include <string.h>

enum { EXIT_USAGE = 2 };

static bool is_help(const char *command) {
    return strcmp(command, "help") == 0 || strcmp(command, "--help") == 0 ||
           strcmp(command, "-h") == 0;
}

static bool write_usage(FILE *stream) {
    static const char usage[] = "Usage: bootstrap-c help\n\n"
                                "The C bootstrap compiler cannot build packages yet.\n";
    return fputs(usage, stream) != EOF && fflush(stream) == 0;
}

int main(int argc, char **argv) {
    int written = -1;
    if (argc < 2) {
        written = fputs("error: no command\n\n", stderr);
    } else if (!is_help(argv[1])) {
        written = fprintf(stderr, "error: no command `%s`\n\n", argv[1]);
    } else if (argc == 2) {
        return write_usage(stdout) ? EXIT_SUCCESS : EXIT_FAILURE;
    } else if (argv[2][0] == '-') {
        written = fprintf(stderr, "error: no option `%s`\n\n", argv[2]);
    } else {
        written = fprintf(stderr, "error: one argument too many: `%s`\n\n", argv[2]);
    }
    if (written < 0 || !write_usage(stderr)) {
        return EXIT_FAILURE;
    }
    return EXIT_USAGE;
}
