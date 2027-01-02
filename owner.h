#pragma once
#include <QDateTime>
#include <QHash>
#include <QJsonObject>
#include <QObject>
#include <QProcess>
#include <QStringList>
#include <QTimer>
#include <QVariantList>
#include <functional>

// What the owner sees and does in the app. It reads the same policies, records and receipts that Commander's
// programs use, and it can only take access away: end one permission, stop one command, or stop everything.
// The one thing that gives access back is undoing a stop, and that asks for the account's password first.
class Owner : public QObject {
 Q_OBJECT
 Q_PROPERTY(QString device READ device NOTIFY changed)
 Q_PROPERTY(QString client READ client NOTIFY changed)
 Q_PROPERTY(QString trouble READ trouble NOTIFY changed)
 Q_PROPERTY(bool stopped READ stopped NOTIFY changed)
 Q_PROPERTY(bool partlyStopped READ partlyStopped NOTIFY changed)
 Q_PROPERTY(QVariantList permissions READ permissions NOTIFY changed)
 Q_PROPERTY(QVariantList running READ running NOTIFY changed)
 Q_PROPERTY(QVariantList ended READ ended NOTIFY changed)
 Q_PROPERTY(QVariantList receipts READ receipts NOTIFY receiptsChanged)
 Q_PROPERTY(QString receiptState READ receiptState NOTIFY receiptsChanged)
 Q_PROPERTY(QString receiptTrouble READ receiptTrouble NOTIFY receiptsChanged)
 Q_PROPERTY(QString link READ link NOTIFY linkChanged)
 Q_PROPERTY(bool busy READ busy NOTIFY busyChanged)
 Q_PROPERTY(QString notice READ notice NOTIFY noticeChanged)
public:
 struct Places { QString config, state; };
 static Places usual();
 explicit Owner(Places places,QObject *parent=nullptr);

 QString device() const{return m_device;}
 QString client() const{return m_client;}
 QString trouble() const{return m_trouble;}
 bool stopped() const{return m_stopped;}
 bool partlyStopped() const{return m_partly;}
 QVariantList permissions() const{return m_permissions;}
 QVariantList running() const{return m_running;}
 QVariantList ended() const{return m_ended;}
 QVariantList receipts() const{return m_receipts;}
 QString receiptState() const{return m_receiptState;}
 QString receiptTrouble() const{return m_receiptTrouble;}
 QString link() const{return m_link;}
 bool busy() const{return m_busy;}
 QString notice() const{return m_notice;}

 Q_INVOKABLE void refresh();
 Q_INVOKABLE bool endPermission(const QString &key);
 Q_INVOKABLE bool stopCommand(const QString &name);
 Q_INVOKABLE bool stopEverything();
 Q_INVOKABLE void turnOnAgain();
 Q_INVOKABLE void startLink();
 Q_INVOKABLE bool saveReceipts(const QUrl &folder);
 Q_INVOKABLE void dismissNotice(){say({});}

 void watch();
 // Replaced by the tests. The real one asks the system for the password.
 std::function<void(std::function<void(bool)>)> authorize;
 // Replaced by the tests and the pictures, which have no services.
 void setLink(const QString &link);
 void setNow(const QDateTime &now){m_now=now;}

 static bool takeOut(const QByteArray &text,const QString &id,QByteArray *result);
 static bool setDisabled(const QByteArray &text,bool disabled,QByteArray *result);
signals:
 void changed();
 void receiptsChanged();
 void linkChanged();
 void busyChanged();
 void noticeChanged();
private:
 enum class Kind{Files,Commands,Merges};
 struct Source{QString file,who,receipts,decisions;Kind kind;};
 struct Log{qint64 read=0;quint64 seq=0;QByteArray last="start";QList<QJsonObject> lines;};
 static const QList<Source> &sources();
 QDateTime now() const{return m_now.isValid()?m_now:QDateTime::currentDateTimeUtc();}
 void say(const QString &text);
 void setBusy(bool busy);
 bool change(const QString &file,const std::function<bool(const QByteArray&,QByteArray*)> &edit);
 void readPolicies();
 void readRecords();
 void readReceipts();
 bool follow(const QString &file,Log *log,QString *why);
 void describe();
 void askLink();
 QString when(const QString &utc,bool withDay=false) const;
 Places m_places;
 QDateTime m_now;
 QString m_device,m_client,m_trouble,m_receiptState="checking",m_receiptTrouble,m_link="none",m_notice;
 bool m_stopped=false,m_partly=false,m_busy=false;
 QVariantList m_permissions,m_running,m_ended,m_receipts;
 QList<QJsonObject> m_records;
 QHash<QString,Log> m_logs;
 QTimer m_timer;
 int m_turn=0;
 qint64 m_describedRead=-1;
 QList<QJsonObject> m_describedRecords;
 QDate m_describedDay;
};
