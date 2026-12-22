#ifndef METT_CORE_H
#define METT_CORE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

/// Inspects EXIF, IPTC, XMP, video tags, and read-only C2PA markers from raw JPEG/PNG/WebP/MP4/MOV bytes.
/// Returns a heap-allocated UTF-8 JSON C string. Free with `mett_free_string`.
char *mett_inspect_image(const uint8_t *ptr, size_t len);

/// Applies metadata edits/strips losslessly to a new buffer.
/// Returns a heap-allocated UTF-8 JSON C string. Free with `mett_free_string`.
char *mett_apply_edits(const uint8_t *ptr, size_t len, const char *edits_json);

/// Inspects any supported image or video file by path (streams MP4/MOV without loading mdat into RAM).
/// Returns a heap-allocated UTF-8 JSON C string. Free with `mett_free_string`.
char *mett_inspect_file(const char *path);

/// Applies metadata edits/strips from input_path to output_path.
/// Returns a heap-allocated UTF-8 JSON C string. Free with `mett_free_string`.
char *mett_apply_edits_file(const char *input_path, const char *output_path, const char *edits_json);

/// Frees a C string previously returned by any `mett_*` function.
void mett_free_string(char *s);

#ifdef __cplusplus
}
#endif

#endif /* METT_CORE_H */
