#pragma once
#include <QObject>
#include <QVariantList>
#include <QVariantMap>
#include <QString>
#include <QUrl>
#include <QDateTime>
class Inventory final : public QObject {
 Q_OBJECT
 Q_PROPERTY(QVariantList rows READ rows NOTIFY changed)
 Q_PROPERTY(int total READ total NOTIFY changed)
 Q_PROPERTY(QVariantMap counts READ counts NOTIFY changed)
 Q_PROPERTY(QString source READ source NOTIFY changed)
 Q_PROPERTY(QString notice READ notice NOTIFY changed)
public:
 using QObject::QObject;
 QVariantList rows() const;
 QVariantMap counts() const;
 int total() const {return records.size();}
 QString source() const {return sourceText;}
 QString notice() const {return noticeText;}
 bool importBytes(const QByteArray &data, const QDateTime &now);
 Q_INVOKABLE void loadDemo();
 Q_INVOKABLE void clear();
 Q_INVOKABLE void importFile(const QUrl &url);
 Q_INVOKABLE void setFilter(const QString &query,const QString &status);
 Q_INVOKABLE void refresh(){emit changed();}
 static QString effectiveStatus(const QVariantMap &record,const QDateTime &now);
signals:
 void changed();
private:
 QVariantList records;
 QString sourceText=QStringLiteral("No data loaded"), noticeText, query, statusFilter=QStringLiteral("all");
 void reject(const QString &reason);
};