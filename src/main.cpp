#include <iostream>
#include <string>
#include <string_view>

namespace {

constexpr std::string_view kVersion = "0.1.0";

void print_help() {
    std::cout
        << "Potato Graphics " << kVersion << "\n"
        << "Lightweight NVIDIA profile utility (development build)\n\n"
        << "Usage:\n"
        << "  potato-graphics.exe [command]\n\n"
        << "Commands:\n"
        << "  help       Show this help\n"
        << "  version    Show version\n"
        << "  status     Show detected platform and integration status\n"
        << "  presets    List planned graphics presets\n";
}

void print_status() {
#ifdef _WIN32
    std::cout << "Platform: Windows\n";
#else
    std::cout << "Platform: non-Windows (development only)\n";
#endif
#if defined(_M_X64) || defined(__x86_64__)
    std::cout << "Architecture: x64\n";
#else
    std::cout << "Architecture: other\n";
#endif
    std::cout
        << "Build: standalone CLI\n"
        << "NVAPI: not yet integrated in this build\n"
        << "Driver profile changes: unavailable (safe read-only scaffold)\n";
}

void print_presets() {
    std::cout
        << "Available preset names (configuration profiles are not active yet):\n"
        << "  low\n"
        << "  medium\n"
        << "  high\n"
        << "  valocraft\n";
}

} // namespace

int main(int argc, char* argv[]) {
    const std::string command = argc > 1 ? argv[1] : "help";

    if (command == "help" || command == "--help" || command == "-h") {
        print_help();
        return 0;
    }
    if (command == "version" || command == "--version") {
        std::cout << kVersion << '\n';
        return 0;
    }
    if (command == "status") {
        print_status();
        return 0;
    }
    if (command == "presets") {
        print_presets();
        return 0;
    }

    std::cerr << "Unknown command: " << command << "\nRun 'potato-graphics.exe help' for usage.\n";
    return 2;
}
