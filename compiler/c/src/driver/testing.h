#pragma once
#include "prepare.h"
#include "process.h"
#include "program.h"
#include "sema/drive/entry.h"

typedef struct {
    const char *executable;
    const Package *package;
    const Test *test;
    const char *shown;
} Listed;

bool passed(const Child *child);
void show_failure(Buffer *out, const Child *child);
int run_tests(Checked *checked, Request *requests, const Command *command);
