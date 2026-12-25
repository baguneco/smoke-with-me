#pragma once

#include <hyprtoolkit/core/Input.hpp>
#include <hyprtoolkit/element/Canvas.hpp>
#include <hyprgraphics/image/PixelBuffer.hpp>

#include <QImage>
#include <QObject>
#include <QWebEngineProfile>
#include <QWebEngineView>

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
    void drawFrame(Hyprgraphics::CPixelBuffer& target,
                   const Hyprtoolkit::SCanvasDrawDetails& details);

  private:
    Hyprutils::Memory::CSharedPointer<Hyprtoolkit::CCanvasElement> canvas_;
    QWebEngineProfile* profile_ = nullptr;
    QWebEngineView* view_ = nullptr;
    QImage frame_;
};
