#pragma once
#include "sema/program.h"

typedef struct Request Request;
struct Request {
    const char *folder;
    Request *next;
};
typedef enum { ALL_PACKAGES, ALL_PROGRAMS, ONE_PROGRAM } Selection;
Text core_version(void);
bool packages_for(Program *program, const char *folder, Selection selection, Request **out);
const char *destination(Program *program, const Package *package);
bool load_packages(Program *program, const Request *requests);
bool report_errors(Program *program);
