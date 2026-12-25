#include "WallpaperClient.hpp"

#include <QCoreApplication>
#include <QByteArray>
#include <QDebug>
#include <QMouseEvent>
#include <QPointer>
#include <QWebEnginePage>
#include <QWebEngineSettings>
#include <QUrl>
#include <QVariant>

#include <algorithm>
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
    view_->settings()->setAttribute(QWebEngineSettings::WebGLEnabled, true);
    view_->page()->setBackgroundColor(Qt::transparent);
    QObject::connect(view_, &QWebEngineView::loadFinished, this,
                     [this](bool ok) {
                         pageLoaded_ = ok;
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
        QCoreApplication::sendEvent(view_, &event);
        return;
    }

    const QPointF position(std::clamp(x, 0, std::max(0, view_->width() - 1)),
                           std::clamp(y, 0, std::max(0, view_->height() - 1)));
    QMouseEvent event(QEvent::MouseMove, position, position, Qt::NoButton,
                      Qt::NoButton, Qt::NoModifier);
    QCoreApplication::sendEvent(view_, &event);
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
    QCoreApplication::sendEvent(view_, &event);
}

void WallpaperClient::captureFrame() {
    if (!pageLoaded_ || capturePending_)
        return;

    capturePending_ = true;
    view_->page()->runJavaScript(
        "(() => { const canvas = document.getElementById('view'); "
        "return canvas ? canvas.toDataURL('image/jpeg', 0.88) : ''; })()",
        [self = QPointer<WallpaperClient>(this)](const QVariant& value) {
            if (!self)
                return;
            self->capturePending_ = false;
            const auto dataUrl = value.toString().toLatin1();
            const QByteArray prefix("data:image/jpeg;base64,");
            if (!dataUrl.startsWith(prefix))
                return;

            const auto encoded = QByteArray::fromBase64(dataUrl.mid(prefix.size()));
            auto nextFrame = QImage::fromData(encoded, "JPEG")
                                 .convertToFormat(QImage::Format_ARGB32);
            if (nextFrame.isNull())
                return;

            self->frame_ = std::move(nextFrame);
            self->canvas_->redraw();
        });
}

void WallpaperClient::drawFrame(cairo_t* cairo,
                                const Hyprutils::Math::CBox&) {
    if (frame_.isNull())
        return;

    cairo_surface_t* surface = cairo_image_surface_create_for_data(
        frame_.bits(), CAIRO_FORMAT_ARGB32, frame_.width(), frame_.height(),
        static_cast<int>(frame_.bytesPerLine()));
    if (cairo_surface_status(surface) != CAIRO_STATUS_SUCCESS) {
        cairo_surface_destroy(surface);
        return;
    }

    cairo_save(cairo);
    cairo_scale(cairo, static_cast<double>(view_->width()) / frame_.width(),
                static_cast<double>(view_->height()) / frame_.height());
    cairo_set_source_surface(cairo, surface, 0, 0);
    cairo_paint(cairo);
    cairo_restore(cairo);
    cairo_surface_destroy(surface);
}
