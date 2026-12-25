#include "WallpaperClient.hpp"

#include <QCoreApplication>
#include <QDebug>
#include <QMouseEvent>
#include <QWebEnginePage>
#include <QUrl>

#include <algorithm>
#include <cstring>
#include <utility>

using namespace Hyprtoolkit;
using namespace Hyprutils::Memory;

WallpaperClient::WallpaperClient(
    CSharedPointer<CCanvasElement> canvas,
    const std::filesystem::path& html,
    const std::filesystem::path& dataPath)
    : canvas_(std::move(canvas)) {
    std::filesystem::create_directories(dataPath / "profile");
    std::filesystem::create_directories(dataPath / "cache");

    profile_ = new QWebEngineProfile("smoke-with-me", this);
    profile_->setPersistentStoragePath(
        QString::fromStdString((dataPath / "profile").string()));
    profile_->setCachePath(
        QString::fromStdString((dataPath / "cache").string()));
    profile_->setPersistentCookiesPolicy(
        QWebEngineProfile::ForcePersistentCookies);

    view_ = new QWebEngineView();
    view_->setAttribute(Qt::WA_DontShowOnScreen);
    view_->setAttribute(Qt::WA_TranslucentBackground);
    view_->setWindowFlags(Qt::FramelessWindowHint | Qt::Tool);
    view_->setPage(new QWebEnginePage(profile_, view_));
    view_->page()->setBackgroundColor(Qt::transparent);
    QObject::connect(view_, &QWebEngineView::loadFinished, this,
                     [](bool ok) {
                         if (!ok)
                             qWarning() << "Could not load wallpaper page";
                     });
    view_->resize(1, 1);
    view_->show();
    view_->load(QUrl::fromLocalFile(
        QString::fromStdString(std::filesystem::absolute(html).string())));
}

WallpaperClient::~WallpaperClient() {
    delete view_;
}

void WallpaperClient::setGeometry(int width, int height) {
    width = std::max(1, width);
    height = std::max(1, height);
    if (view_->width() != width || view_->height() != height)
        view_->resize(width, height);
}

void WallpaperClient::pointerMove(int x, int y, bool leave) {
    if (leave) {
        QEvent event(QEvent::Leave);
        QCoreApplication::sendEvent(view_->viewport(), &event);
        return;
    }

    const QPointF position(std::clamp(x, 0, std::max(0, view_->width() - 1)),
                           std::clamp(y, 0, std::max(0, view_->height() - 1)));
    QMouseEvent event(QEvent::MouseMove, position, position, Qt::NoButton,
                      Qt::NoButton, Qt::NoModifier);
    QCoreApplication::sendEvent(view_->viewport(), &event);
}

void WallpaperClient::pointerButton(
    const Input::SMouseButtonEvent& source) {
    Qt::MouseButton button;
    switch (source.button) {
        case Input::MOUSE_BUTTON_LEFT:
            button = Qt::LeftButton;
            break;
        case Input::MOUSE_BUTTON_RIGHT:
            button = Qt::RightButton;
            break;
        case Input::MOUSE_BUTTON_MIDDLE:
            button = Qt::MiddleButton;
            break;
        default:
            return;
    }

    const QPointF position(
        std::clamp(static_cast<int>(source.local.x), 0,
                   std::max(0, view_->width() - 1)),
        std::clamp(static_cast<int>(source.local.y), 0,
                   std::max(0, view_->height() - 1)));
    const auto type = source.down
                          ? (source.clickCount > 1 ? QEvent::MouseButtonDblClick
                                                   : QEvent::MouseButtonPress)
                          : QEvent::MouseButtonRelease;
    QMouseEvent event(type, position, position, button,
                      source.down ? button : Qt::NoButton, Qt::NoModifier);
    QCoreApplication::sendEvent(view_->viewport(), &event);
}

void WallpaperClient::captureFrame() {
    const auto pixmap = view_->grab();
    if (pixmap.isNull())
        return;

    auto nextFrame = pixmap.toImage().convertToFormat(QImage::Format_ARGB32);
    if (nextFrame.isNull())
        return;
    frame_ = std::move(nextFrame);
    canvas_->redraw();
}

void WallpaperClient::drawFrame(
    Hyprgraphics::CPixelBuffer& target,
    const SCanvasDrawDetails& details) {
    if (frame_.isNull())
        return;

    const auto targetSize = target.size();
    const int targetWidth = static_cast<int>(targetSize.x);
    const int targetHeight = static_cast<int>(targetSize.y);
    const auto frame = frame_.size() == QSize(targetWidth, targetHeight)
                           ? frame_
                           : frame_.scaled(targetWidth, targetHeight,
                                           Qt::IgnoreAspectRatio,
                                           Qt::FastTransformation);
    auto pixels = target.data();
    const int left = std::clamp(static_cast<int>(details.region.x), 0, targetWidth);
    const int top = std::clamp(static_cast<int>(details.region.y), 0, targetHeight);
    const int right = std::clamp(
        static_cast<int>(details.region.x + details.region.w), left, targetWidth);
    const int bottom = std::clamp(
        static_cast<int>(details.region.y + details.region.h), top, targetHeight);
    const size_t stride = target.stride();
    const size_t rowBytes = static_cast<size_t>(right - left) * 4;
    for (int y = top; y < bottom; ++y) {
        const auto offset = static_cast<size_t>(y) * stride +
                            static_cast<size_t>(left) * 4;
        std::memcpy(pixels.data() + offset, frame.constScanLine(y) +
                        static_cast<size_t>(left) * 4, rowBytes);
    }
}
