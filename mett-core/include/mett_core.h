#ifndef METT_CORE_H
#define METT_CORE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/// Inspects EXIF, IPTC, XMP, and read-only C2PA markers from raw JPEG/PNG/WebP bytes.
/// Returns a heap-allocated UTF-8 JSON C string. Free with `mett_free_string`.
char *mett_inspect_image(const uint8_t *ptr, size_t len);

/// Applies EXIF, IPTC, and XMP edits/strips losslessly to a new buffer.
/// Returns a heap-allocated UTF-8 JSON C string. Free with `mett_free_string`.
char *mett_apply_edits(const uint8_t *ptr, size_t len, const char *edits_json);

/// Frees a C string returned by `mett_inspect_image` or `mett_apply_edits`.
void mett_free_string(char *s);

#ifdef __cplusplus
}
#endif

#endif /* METT_CORE_H */
