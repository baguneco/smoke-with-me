#include "Paths.hpp"

#include <cstdlib>

namespace smoke {

std::filesystem::path dataDirectory() {
    if (const char* xdg = std::getenv("XDG_DATA_HOME"); xdg && *xdg)
        return std::filesystem::path(xdg) / "smoke-with-me";
    if (const char* home = std::getenv("HOME"); home && *home)
        return std::filesystem::path(home) / ".local/share/smoke-with-me";
    return std::filesystem::temp_directory_path() / "smoke-with-me";
}

} // namespace smoke
