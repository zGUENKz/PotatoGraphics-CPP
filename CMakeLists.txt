cmake_minimum_required(VERSION 3.20)
project(PotatoGraphics VERSION 0.1.0 LANGUAGES CXX)

add_executable(potato-graphics
    src/main.cpp
)

target_compile_features(potato-graphics PRIVATE cxx_std_17)

if(MSVC)
    target_compile_options(potato-graphics PRIVATE /W4 /permissive- /O1 /Gy /Gw)
    target_link_options(potato-graphics PRIVATE /INCREMENTAL:NO /OPT:REF /OPT:ICF)
    target_compile_definitions(potato-graphics PRIVATE WIN32_LEAN_AND_MEAN NOMINMAX)
else()
    target_compile_options(potato-graphics PRIVATE -Wall -Wextra -Wpedantic)
endif()

set_target_properties(potato-graphics PROPERTIES
    CXX_EXTENSIONS OFF
    RUNTIME_OUTPUT_DIRECTORY "${CMAKE_BINARY_DIR}/bin"
)
