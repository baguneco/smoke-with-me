#include "WallpaperClient.hpp"

#include <QCoreApplication>
#include <QDebug>
#include <QMouseEvent>
#include <QPointer>
#include <QWebEnginePage>
#include <QWebEngineSettings>
#include <QUrl>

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
        return;
    }
    dispatchMouse("mousemove", x, y, -1, pressedButtons_);
}

void WallpaperClient::pointerButton(
    const Input::SMouseButtonEvent& source) {
    int button;
    switch (source.button) {
        case Input::MOUSE_BUTTON_LEFT:
            button = 0;
            break;
        case Input::MOUSE_BUTTON_RIGHT:
            button = 2;
            break;
        case Input::MOUSE_BUTTON_MIDDLE:
            button = 1;
            break;
        default:
            return;
    }

    const int x = static_cast<int>(source.local.x);
    const int y = static_cast<int>(source.local.y);
    const int mask = button == 0 ? 1 : button == 2 ? 2 : 4;
    if (source.down)
        pressedButtons_ |= mask;
    else
        pressedButtons_ &= ~mask;
    dispatchMouse(source.down ? "mousedown" : "mouseup", x, y, button,
                  pressedButtons_, static_cast<int>(source.clickCount));
    if (!source.down)
        dispatchMouse("click", x, y, button, 0,
                      static_cast<int>(source.clickCount));
}

void WallpaperClient::dispatchMouse(const char* type, int x, int y,
                                    int button, int buttons, int detail) {
    if (!pageLoaded_)
        return;
    x = std::clamp(x, 0, std::max(0, view_->width() - 1));
    y = std::clamp(y, 0, std::max(0, view_->height() - 1));
    const QString script =
        QStringLiteral("(() => { const x=%1,y=%2,b=%3,bs=%4,d=%5; "
                       "const target=document.elementFromPoint(x,y)||document; "
                       "target.dispatchEvent(new MouseEvent('%6',{bubbles:true," 
                       "cancelable:true,view:window,clientX:x,clientY:y," 
                       "button:b,buttons:bs,detail:d})); })()")
            .arg(x).arg(y).arg(button).arg(buttons).arg(detail)
            .arg(QString::fromLatin1(type));
    view_->page()->runJavaScript(script);
}

void WallpaperClient::captureFrame() {
    if (!pageLoaded_)
        return;
    auto nextFrame = view_->grab().toImage().convertToFormat(QImage::Format_ARGB32);
    if (nextFrame.isNull())
        return;
    frame_ = std::move(nextFrame);
    canvas_->redraw();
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
