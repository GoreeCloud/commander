#pragma once
#include <QObject>
#include <QSet>
#include <QVariantMap>
#include <functional>
class Owner;
// Short messages when something happens while the app is open. They never name a folder, a file or a command.
class Notes : public QObject {
 Q_OBJECT
 Q_PROPERTY(QVariantMap on READ on NOTIFY changed)
 Q_PROPERTY(QString others READ others NOTIFY changed)
 Q_PROPERTY(QString trouble READ trouble NOTIFY changed)
public:
 explicit Notes(Owner *owner,QObject *parent=nullptr);
 QVariantMap on() const{return m_on;}
 // GoreeCloud Notify: none (its sender is not here), off, asking or on.
 QString others() const{return m_others;}
 QString trouble() const{return m_trouble;}
 Q_INVOKABLE void choose(const QString &kind,bool on);
 Q_INVOKABLE void connectOthers();
 Q_INVOKABLE void disconnectOthers();
 // Remembers how things are now, so that only what comes later is told.
 void start();
 static QStringList kinds();
 // Replaced by the tests.
 std::function<void(const QString &title,const QString &body,bool urgent)> desktop;
 std::function<void(const QStringList &words,std::function<void(int)> done)> sender;
 void lookForSender(const QString &program);
signals:
 void changed();
private:
 void look();
 void tell(const QString &kind,const QString &title,const QString &body,bool urgent=false);
 struct Seen{QSet<QString> running,ended;qsizetype refused=0;QString link,receipts;};
 Seen now() const;
 Owner *m_owner;
 QVariantMap m_on;
 QString m_others="none",m_trouble,m_program;
 Seen m_seen;
 bool m_started=false;
};
