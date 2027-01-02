#pragma once
#include <QNetworkAccessManager>
#include <QObject>
#include <QUrl>
#include <functional>
// The AI section. Nothing is preset and nothing is used until the owner picks it. The token and the key are kept in
// the computer's password store, never in a file of this app, and go out only when the owner presses the button to test them.
class Ai : public QObject {
 Q_OBJECT
 Q_PROPERTY(QString use READ use NOTIFY changed)
 Q_PROPERTY(QString address READ address NOTIFY changed)
 Q_PROPERTY(bool serverSaved READ serverSaved NOTIFY changed)
 Q_PROPERTY(bool routerSaved READ routerSaved NOTIFY changed)
 Q_PROPERTY(bool busy READ busy NOTIFY changed)
 Q_PROPERTY(bool good READ good NOTIFY changed)
 Q_PROPERTY(QString notice READ notice NOTIFY changed)
public:
 explicit Ai(QObject *parent=nullptr);
 QString use() const{return m_use;}
 QString address() const{return m_address;}
 bool serverSaved() const{return m_server;}
 bool routerSaved() const{return m_router;}
 bool busy() const{return m_busy;}
 bool good() const{return m_good;}
 QString notice() const{return m_notice;}
 Q_INVOKABLE void choose(const QString &which);
 // Without a secret, the saved one is tested again.
 Q_INVOKABLE void testAndSave(const QString &which,const QString &address,const QString &secret);
 Q_INVOKABLE void remove(const QString &which);
 static QUrl goodAddress(const QString &text);
 // The password store, in the background. Replaced by the tests.
 struct Store{
  std::function<void(QString which,QByteArray secret,std::function<void(bool)>)> put;
  std::function<void(QString which,std::function<void(QByteArray)>)> get;
  std::function<void(QString which,std::function<void(bool)>)> drop;
 } store;
 // Answers with the HTTP status, or 0 when nobody answered. Replaced by the tests.
 std::function<void(const QUrl &url,const QByteArray &secret,std::function<void(int)>)> ask;
signals:
 void changed();
private:
 void say(const QString &text,bool good=false);
 void test(const QString &which,const QUrl &url,const QByteArray &secret,bool save);
 QNetworkAccessManager m_net;
 QString m_use="none",m_address,m_notice;
 bool m_server=false,m_router=false,m_busy=false,m_good=false;
};
