#include <hyprtoolkit/core/Backend.hpp>
#include <hyprtoolkit/element/Canvas.hpp>
#include <hyprtoolkit/types/SizeType.hpp>
#include <hyprtoolkit/window/Window.hpp>

#include "Paths.hpp"
#include "WallpaperClient.hpp"

#include <QApplication>
#include <QCoreApplication>
#include <QEventLoop>

#include <chrono>
#include <csignal>
#include <cmath>
#include <exception>
#include <filesystem>
#include <iostream>
#include <memory>

using namespace std::chrono_literals;
using namespace Hyprtoolkit;
using namespace Hyprutils::Memory;
using namespace Hyprutils::Math;

namespace {

volatile std::sig_atomic_t stopping = 0;

void handleSignal(int) {
    stopping = 1;
}

int run(int argc, char** argv) {
    const std::filesystem::path html =
        argc > 1 ? argv[1] : "dist/index.html";
    if (!std::filesystem::is_regular_file(html)) {
        std::cerr << "Wallpaper HTML not found: " << html << '\n'
                  << "Pass the path to dist/index.html as the first argument.\n";
        return 2;
    }

    QCoreApplication::setAttribute(Qt::AA_ShareOpenGLContexts);
    int qtArgc = 1;
    char* qtArgv[] = {argv[0], nullptr};
    QApplication qtApp(qtArgc, qtArgv);
    qtApp.setApplicationName("Smoke with Me");
    qtApp.setQuitOnLastWindowClosed(false);

    const auto dataPath = std::filesystem::absolute(smoke::dataDirectory());
    std::filesystem::create_directories(dataPath);

    auto backend = IBackend::create();
    if (!backend) {
        std::cerr << "Could not initialize Hyprtoolkit Wayland backend\n";
        return 3;
    }

    const auto outputs = backend->getOutputs();
    if (outputs.empty()) {
        backend->destroy();
        std::cerr << "No Wayland outputs found\n";
        return 4;
    }

    const auto output = outputs.front();
    auto window = CWindowBuilder::begin()
                      ->type(HT_WINDOW_LAYER)
                      ->layer(HT_LAYER_BACKGROUND)
                      ->anchor(HT_LAYER_ANCHOR_ALL)
                      ->exclusiveZone(-1)
                      ->kbInteractive(HT_LAYER_KEYBOARD_NONE)
                      ->prefferedOutput(output)
                      ->preferredSize({0, 0})
                      ->appTitle("Smoke with Me")
                      ->appClass("smoke-with-me")
                      ->commence();

    WallpaperClient* client = nullptr;
    auto canvas = CCanvasBuilder::begin()
                      ->size(CDynamicSize{CDynamicSize::HT_SIZE_PERCENT,
                                          CDynamicSize::HT_SIZE_PERCENT,
                                          {1.F, 1.F}})
                      ->draw([&client](Hyprgraphics::CPixelBuffer& pixels,
                                       const SCanvasDrawDetails& details) {
                          if (client)
                              client->drawFrame(pixels, details);
                      })
                      ->commence();
    canvas->setGrow(true, true);
    window->m_rootElement->addChild(canvas);
    window->open();

    auto wallpaper = std::make_unique<WallpaperClient>(canvas, html, dataPath);
    client = wallpaper.get();

    const auto updateGeometry = [&] {
        const auto pixelSize = window->pixelSize();
        const auto rawScale = window->scale();
        const auto scale = rawScale > 0.F ? rawScale : 1.F;
        client->setGeometry(
            static_cast<int>(std::lround(pixelSize.x / scale)),
            static_cast<int>(std::lround(pixelSize.y / scale)));
    };
    updateGeometry();

    canvas->setReceivesMouse(true);
    canvas->setMouseMove([client](const Vector2D& position) {
        client->pointerMove(static_cast<int>(position.x),
                            static_cast<int>(position.y));
    });
    canvas->setMouseLeave([client] {
        client->pointerMove(0, 0, true);
    });
    canvas->setMouseButton2([client](const Input::SMouseButtonEvent& event) {
        client->pointerButton(event);
    });

    std::signal(SIGINT, handleSignal);
    std::signal(SIGTERM, handleSignal);
    auto pump = backend->addRepeatingTimer(16ms, [&backend, window, client] {
        QCoreApplication::processEvents(QEventLoop::AllEvents, 5);
        const auto pixelSize = window->pixelSize();
        const auto rawScale = window->scale();
        const auto scale = rawScale > 0.F ? rawScale : 1.F;
        client->setGeometry(
            static_cast<int>(std::lround(pixelSize.x / scale)),
            static_cast<int>(std::lround(pixelSize.y / scale)));
        client->captureFrame();
        if (stopping) {
            window->close();
            backend->destroy();
        }
    });
    (void)pump;

    backend->enterLoop();
    client = nullptr;
    return 0;
}

} // namespace

int main(int argc, char** argv) {
    try {
        return run(argc, argv);
    } catch (const std::exception& error) {
        std::cerr << "Smoke with Me Linux: " << error.what() << '\n';
        return 1;
    }
}
