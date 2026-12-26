// Thin C ABI wrapper around MIT Animation Compression Library (ACL 2.0-2.2)
// to decompress War Thunder's Dagor Engine `ANIM` (v0x300, ACL v2.1.0 `qvvf`)
// skeletal animation tracks directly from unpacked `.grp` archives.

#include <acl/core/track_writer.h>
#include <acl/decompression/decompress.h>
#include <cstdint>

namespace {

struct WtAclTransform {
    float rotation[4];    // xyzw
    float translation[3]; // xyz
    float scale[3];       // xyz
};

static_assert(sizeof(WtAclTransform) == 40 && alignof(WtAclTransform) == 4);

struct WtTrackWriter : acl::track_writer {
    WtAclTransform* row;

    void RTM_SIMD_CALL write_rotation(uint32_t track_index, rtm::quatf_arg0 value) {
        rtm::quat_store(value, row[track_index].rotation);
    }

    void RTM_SIMD_CALL write_translation(uint32_t track_index, rtm::vector4f_arg0 value) {
        rtm::vector_store3(value, row[track_index].translation);
    }

    void RTM_SIMD_CALL write_scale(uint32_t track_index, rtm::vector4f_arg0 value) {
        rtm::vector_store3(value, row[track_index].scale);
    }
};

struct WtDecompressionSettings : acl::default_transform_decompression_settings {
    static constexpr bool is_version_supported(acl::compressed_tracks_version16 version) {
        return version >= acl::compressed_tracks_version16::first &&
               version <= acl::compressed_tracks_version16::latest;
    }
};

using WtDecoder = acl::decompression_context<WtDecompressionSettings>;

} // namespace

extern "C" bool wt_acl_inspect(
    const void* aligned_data,
    uint32_t* out_num_tracks,
    uint32_t* out_num_samples,
    float* out_sample_rate
) noexcept {
    if (!aligned_data || !out_num_tracks || !out_num_samples || !out_sample_rate) {
        return false;
    }
    const auto* tracks = acl::make_compressed_tracks(aligned_data);
    if (!tracks) {
        return false;
    }
    // Note: skip checksum verification only if needed? First check standard validity.
    if (tracks->is_valid(false).any()) {
        return false;
    }
    WtDecoder decoder;
    if (!decoder.initialize(*tracks)) {
        return false;
    }
    *out_num_tracks = tracks->get_num_tracks();
    *out_num_samples = tracks->get_num_samples_per_track();
    *out_sample_rate = tracks->get_sample_rate();
    return true;
}

extern "C" bool wt_acl_decode_all(
    const void* aligned_data,
    uint32_t num_samples,
    uint32_t num_tracks,
    WtAclTransform* output
) noexcept {
    if (!aligned_data || !output || num_samples == 0 || num_tracks == 0) {
        return false;
    }
    const auto* tracks = acl::make_compressed_tracks(aligned_data);
    if (!tracks || tracks->is_valid(false).any()) {
        return false;
    }
    if (tracks->get_num_tracks() != num_tracks ||
        tracks->get_num_samples_per_track() != num_samples) {
        return false;
    }
    WtDecoder decoder;
    if (!decoder.initialize(*tracks)) {
        return false;
    }
    const float sample_rate = tracks->get_sample_rate();
    if (!(sample_rate > 0.0f)) {
        return false;
    }
    WtTrackWriter writer;
    for (uint32_t s = 0; s < num_samples; ++s) {
        writer.row = output + static_cast<size_t>(s) * static_cast<size_t>(num_tracks);
        // Initialize default identity values in case a track omits scale/translation.
        for (uint32_t t = 0; t < num_tracks; ++t) {
            writer.row[t].rotation[0] = 0.0f;
            writer.row[t].rotation[1] = 0.0f;
            writer.row[t].rotation[2] = 0.0f;
            writer.row[t].rotation[3] = 1.0f;
            writer.row[t].translation[0] = 0.0f;
            writer.row[t].translation[1] = 0.0f;
            writer.row[t].translation[2] = 0.0f;
            writer.row[t].scale[0] = 1.0f;
            writer.row[t].scale[1] = 1.0f;
            writer.row[t].scale[2] = 1.0f;
        }
        const float sample_time = static_cast<float>(s) / sample_rate;
        decoder.seek(sample_time, acl::sample_rounding_policy::nearest);
        decoder.decompress_tracks(writer);
    }
    return true;
}
