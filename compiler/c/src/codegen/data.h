#pragma once
#include "sema/program/checked.h"
#include "source/text.h"

typedef struct ImageData ImageData;
const ImageData *link_data(const Checked *checked, const bool *reachable);
size_t plain_offset(const ImageData *data);
size_t data_offset(const ImageData *data, size_t source);
const Relocation *data_relocations(const ImageData *data);
size_t emit_data(const ImageData *data, Buffer *image, uint64_t base);
// The data is at `start` in the image, and the code finds it at `site`.
void patch_tables(Buffer *image, const ImageData *data, size_t start, size_t site,
                  const size_t *entries);
