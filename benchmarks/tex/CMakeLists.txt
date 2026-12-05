add_executable(texture_api_bench texture_api_bench.cpp)
target_link_libraries(texture_api_bench PRIVATE btu::btu)

add_executable(texture_optimize_bench texture_optimize_bench.cpp)
target_link_libraries(texture_optimize_bench PRIVATE btu::btu)

if(BETHUTIL_TEX_MIPPLE_BACKEND)
  target_compile_definitions(texture_api_bench PRIVATE BETHUTIL_TEX_BENCH_MIPPLE=1)
  target_compile_definitions(texture_optimize_bench PRIVATE BETHUTIL_TEX_BENCH_MIPPLE=1)
else()
  target_compile_definitions(texture_api_bench PRIVATE BETHUTIL_TEX_BENCH_MIPPLE=0)
  target_compile_definitions(texture_optimize_bench PRIVATE BETHUTIL_TEX_BENCH_MIPPLE=0)
endif()

set(BASISU_SOURCE_DIR "" CACHE PATH "Basis Universal source tree for the optional bc7f benchmark")
set(BASISU_ENCODER_LIBRARY "" CACHE FILEPATH "Basis Universal libbasisu_encoder.a for the optional bc7f benchmark")
if(BASISU_SOURCE_DIR OR BASISU_ENCODER_LIBRARY)
  if(NOT BASISU_SOURCE_DIR OR NOT BASISU_ENCODER_LIBRARY)
    message(FATAL_ERROR "Set both BASISU_SOURCE_DIR and BASISU_ENCODER_LIBRARY to enable the bc7f benchmark")
  endif()

  find_package(OpenMP REQUIRED COMPONENTS CXX)
  find_package(Threads REQUIRED)
  add_executable(texture_api_bench_basis texture_api_bench.cpp)
  target_include_directories(texture_api_bench_basis PRIVATE "${BASISU_SOURCE_DIR}/transcoder")
  target_compile_definitions(
    texture_api_bench_basis
    PRIVATE BETHUTIL_TEX_BENCH_BASIS_BC7F=1
            BASISD_SUPPORT_KTX2_ZSTD=1
            BASISU_DISABLE_ANDROID_ASTC_DECOMP=0
            BASISU_SUPPORT_ASTCENC=0
            BASISU_USE_WUFFS_LDR_LOADER=1
            BASISU_SUPPORT_SSE=1)
  target_compile_options(
    texture_api_bench_basis
    PRIVATE "$<$<CXX_COMPILER_ID:GNU,Clang>:-msse4.1>"
            "$<$<CXX_COMPILER_ID:GNU,Clang>:-fno-strict-aliasing>")
  target_link_libraries(
    texture_api_bench_basis
    PRIVATE btu::btu "${BASISU_ENCODER_LIBRARY}" OpenMP::OpenMP_CXX Threads::Threads)
endif()
