// A small C interface to the Animation Compression Library (MIT licence, see vendor/LICENSE-ACL).
#include <acl/core/track_writer.h>
#include <acl/decompression/decompress.h>
#ifdef FC_ENCODE
#include <acl/core/ansi_allocator.h>
#include <acl/compression/compress.h>
#include <acl/compression/output_stats.h>
#endif

namespace {
struct Transform {
    float translation[3], rotation[4], scale[3];
};

struct Writer : acl::track_writer {
    Transform* row;
    void RTM_SIMD_CALL write_rotation(uint32_t i, rtm::quatf_arg0 v) { rtm::quat_store(v, row[i].rotation); }
    void RTM_SIMD_CALL write_translation(uint32_t i, rtm::vector4f_arg0 v) { rtm::vector_store3(v, row[i].translation); }
    void RTM_SIMD_CALL write_scale(uint32_t i, rtm::vector4f_arg0 v) { rtm::vector_store3(v, row[i].scale); }
};

// Reads the streams of all versions and formats.
using Decoder = acl::decompression_context<acl::debug_transform_decompression_settings>;
}

// `data` has to be aligned to 16 bytes. Returns 0, or the number of the check that failed.
extern "C" int fc_acl_info(const void* data, uint32_t size, uint32_t* tracks, uint32_t* samples, float* duration) noexcept {
    const auto* stream = static_cast<const acl::compressed_tracks*>(data);
    if (size < 64 || stream->get_size() != size)
        return 1;
    // Also compares the checksum, so that a damaged stream is not read.
    if (stream->is_valid(true).any())
        return 2;
    if (stream->get_track_type() != acl::track_type8::qvvf)
        return 3;
    Decoder decoder;
    if (!decoder.initialize(*stream))
        return 4;
    *tracks = stream->get_num_tracks();
    *samples = stream->get_num_samples_per_track();
    *duration = stream->get_finite_duration();
    return 0;
}

extern "C" bool fc_acl_read(const void* data, uint32_t count, float duration, Transform* out) noexcept {
    const auto& stream = *static_cast<const acl::compressed_tracks*>(data);
    Decoder decoder;
    if (!decoder.initialize(stream))
        return false;
    Writer writer;
    for (uint32_t i = 0; i < count; ++i) {
        writer.row = out + i * stream.get_num_tracks();
        decoder.seek(count > 1 ? duration * float(i) / float(count - 1) : 0.0F, acl::sample_rounding_policy::none);
        decoder.decompress_tracks(writer);
    }
    return true;
}

#ifdef FC_ENCODE
extern "C" uint32_t fc_acl_write(uint32_t tracks, uint32_t samples, float rate, const Transform* in, uint8_t* out, uint32_t room) noexcept {
    acl::ansi_allocator allocator;
    acl::track_array_qvvf list(allocator, tracks);
    for (uint32_t t = 0; t < tracks; ++t) {
        acl::track_desc_transformf desc;
        desc.output_index = t;
        desc.precision = 0.0001F;
        desc.shell_distance = 1.0F;
        auto track = acl::track_qvvf::make_reserve(desc, allocator, samples, rate);
        for (uint32_t s = 0; s < samples; ++s) {
            const Transform& x = in[s * tracks + t];
            track[s] = rtm::qvvf{rtm::quat_load(x.rotation), rtm::vector_load3(x.translation), rtm::vector_load3(x.scale)};
        }
        list[t] = std::move(track);
    }
    auto settings = acl::get_default_compression_settings();
    acl::output_stats stats;
    acl::compressed_tracks* packed = nullptr;
    if (acl::compress_track_list(allocator, list, settings, packed, stats).any())
        return 0;
    const uint32_t size = packed->get_size();
    if (size <= room)
        std::memcpy(out, packed, size);
    allocator.deallocate(packed, size);
    return size <= room ? size : 0;
}
#endif
