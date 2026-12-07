find_program(CARGO_EXECUTABLE cargo REQUIRED)

set(RUST_CRATE_DIR "${CMAKE_CURRENT_SOURCE_DIR}/../../rust/btu_tex")
set(RUST_TARGET_DIR "${CMAKE_CURRENT_BINARY_DIR}/rust-target")
file(GLOB_RECURSE RUST_TEX_SOURCES CONFIGURE_DEPENDS
     "${RUST_CRATE_DIR}/src/*.rs" "${RUST_CRATE_DIR}/examples/*.rs")
list(APPEND RUST_TEX_SOURCES "${RUST_CRATE_DIR}/Cargo.toml"
     "${RUST_CRATE_DIR}/Cargo.lock")

function(add_rust_tex_benchmark target example)
  set(output "${CMAKE_CURRENT_BINARY_DIR}/${target}${CMAKE_EXECUTABLE_SUFFIX}")
  set(cargo_output
      "${RUST_TARGET_DIR}/release/examples/${example}${CMAKE_EXECUTABLE_SUFFIX}"
  )
  add_custom_command(
    OUTPUT "${output}"
    COMMAND
      "${CMAKE_COMMAND}" -E env "CARGO_TARGET_DIR=${RUST_TARGET_DIR}"
      "${CARGO_EXECUTABLE}" build --locked --release --example "${example}"
      --manifest-path "${RUST_CRATE_DIR}/Cargo.toml"
    COMMAND "${CMAKE_COMMAND}" -E copy_if_different "${cargo_output}"
            "${output}"
    DEPENDS ${RUST_TEX_SOURCES}
    WORKING_DIRECTORY "${RUST_CRATE_DIR}"
    COMMENT "Building Rust texture benchmark ${target}"
    VERBATIM)
  add_custom_target("${target}_build" DEPENDS "${output}")
endfunction()

add_rust_tex_benchmark(texture_api_bench texture_api_bench)
add_rust_tex_benchmark(texture_optimize_bench texture_optimize_bench)
