#pragma once

#include <hyprtoolkit/core/Input.hpp>
#include <hyprtoolkit/element/Canvas.hpp>
#include <hyprutils/math/Box.hpp>

#include <QImage>
#include <QObject>
#include <QPointer>
#include <QWebEngineProfile>
#include <QWebEngineView>

#include <cairo/cairo.h>
#include <filesystem>

class WallpaperClient final : public QObject {
  public:
    explicit WallpaperClient(
        Hyprutils::Memory::CSharedPointer<Hyprtoolkit::CCanvasElement> canvas,
        const std::filesystem::path& html,
        const std::filesystem::path& dataPath);
    ~WallpaperClient() override;

    void setGeometry(int width, int height);
    void pointerMove(int x, int y, bool leave = false);
    void pointerButton(const Hyprtoolkit::Input::SMouseButtonEvent& event);
    void captureFrame();
    void drawFrame(cairo_t* cairo,
                   const Hyprutils::Math::CBox& region);

  private:
    void dispatchMouse(const char* type, int x, int y, int button = -1,
                       int buttons = 0, int detail = 0);
    Hyprutils::Memory::CSharedPointer<Hyprtoolkit::CCanvasElement> canvas_;
    QWebEngineProfile* profile_ = nullptr;
    QWebEngineView* view_ = nullptr;
    QImage frame_;
    bool pageLoaded_ = false;
    int pressedButtons_ = 0;
};
