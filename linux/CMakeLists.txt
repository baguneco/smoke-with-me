cmake_minimum_required(VERSION 3.25)
project(smoke_with_me_linux LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 23)
set(CMAKE_CXX_STANDARD_REQUIRED ON)
set(CMAKE_CXX_EXTENSIONS OFF)

find_package(PkgConfig REQUIRED)
find_package(Qt6 6.4 REQUIRED COMPONENTS Widgets WebEngineWidgets)
pkg_check_modules(CAIRO REQUIRED IMPORTED_TARGET cairo)
pkg_check_modules(LIBDRM REQUIRED IMPORTED_TARGET libdrm)
pkg_check_modules(HYPRTOOLKIT REQUIRED IMPORTED_TARGET hyprtoolkit>=0.8.0)

add_executable(smoke-with-me-linux
    main.cpp
    Paths.cpp
    WallpaperClient.cpp
)
target_link_libraries(smoke-with-me-linux PRIVATE
    PkgConfig::HYPRTOOLKIT
    PkgConfig::CAIRO
    PkgConfig::LIBDRM
    Qt6::Widgets
    Qt6::WebEngineWidgets
)
