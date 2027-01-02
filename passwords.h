#pragma once
#include <QByteArray>
#include <QString>
// The computer's own password store, through the Secret Service that GNOME, KDE and others offer.
// Every call may wait for the owner to unlock it, so none belongs in the thread that draws the window.
namespace passwords {
bool put(const QString &what,const QString &label,const QByteArray &secret);
QByteArray get(const QString &what);
bool drop(const QString &what);
}
