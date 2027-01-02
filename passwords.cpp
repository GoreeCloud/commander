#include "passwords.h"
#include <QDBusArgument>
#include <QDBusConnection>
#include <QDBusConnectionInterface>
#include <QDBusMessage>
#include <QDBusMetaType>
#include <QDBusObjectPath>
#include <QDBusVariant>
#include <QEventLoop>
#include <QMap>
#include <QTimer>
#include <QVariantMap>

using Words=QMap<QString,QString>;
struct Secret{QDBusObjectPath session;QByteArray parameters,value;QString type;};
Q_DECLARE_METATYPE(Secret)
Q_DECLARE_METATYPE(Words)
static QDBusArgument &operator<<(QDBusArgument &a,const Secret &s){a.beginStructure();a<<s.session<<s.parameters<<s.value<<s.type;a.endStructure();return a;}
static const QDBusArgument &operator>>(const QDBusArgument &a,Secret &s){a.beginStructure();a>>s.session>>s.parameters>>s.value>>s.type;a.endStructure();return a;}

// Waits for the answer to a question that the password store asks the owner.
class Answer : public QObject {
 Q_OBJECT
public:
 bool done=false,given=false;QEventLoop loop;
public slots:
 void completed(bool dismissed,const QDBusVariant&){done=true;given=!dismissed;loop.quit();}
};

namespace {
const QString service="org.freedesktop.secrets",root="/org/freedesktop/secrets",api="org.freedesktop.Secret.";
const QString collection="/org/freedesktop/secrets/aliases/default";
constexpr int soon=8000,patient=120000;

struct Talk{
 QDBusConnection bus=QDBusConnection::sessionBus();
 QDBusObjectPath session;
 QVariantList call(const QString &path,const QString &kind,const QString &method,const QVariantList &with){
  auto m=QDBusMessage::createMethodCall(service,path,api+kind,method);m.setArguments(with);
  const auto r=bus.call(m,QDBus::Block,soon);
  return r.type()==QDBusMessage::ReplyMessage?r.arguments():QVariantList();
 }
 bool begin(){
  static const bool known=[]{qDBusRegisterMetaType<Secret>();qDBusRegisterMetaType<Words>();return true;}();
  Q_UNUSED(known);
  // The secret only crosses this account's own bus, inside this computer.
  const auto r=call(root,"Service","OpenSession",{QString("plain"),QVariant::fromValue(QDBusVariant(QString()))});
  if(r.size()==2)session=r[1].value<QDBusObjectPath>();
  return !session.path().isEmpty();
 }
 bool answered(const QDBusObjectPath &prompt){
  if(prompt.path()=="/"||prompt.path().isEmpty())return true;
  Answer a;
  if(!bus.connect(service,prompt.path(),api+"Prompt","Completed",&a,SLOT(completed(bool,QDBusVariant))))return false;
  call(prompt.path(),"Prompt","Prompt",{QString()});
  if(!a.done){QTimer::singleShot(patient,&a.loop,&QEventLoop::quit);a.loop.exec();}
  return a.done&&a.given;
 }
 bool unlock(const QDBusObjectPath &what){
  const auto r=call(root,"Service","Unlock",{QVariant::fromValue(QList<QDBusObjectPath>{what})});
  return r.size()==2&&answered(r[1].value<QDBusObjectPath>());
 }
 QList<QDBusObjectPath> find(const QString &what){
  const auto r=call(root,"Service","SearchItems",{QVariant::fromValue(Words{{"application","com.goreecloud.commander"},{"purpose",what}})});
  QList<QDBusObjectPath> out;
  for(const auto &part:r)out+=qdbus_cast<QList<QDBusObjectPath>>(part);
  return out;
 }
 void end(){if(!session.path().isEmpty())call(session.path(),"Session","Close",{});}
 ~Talk(){end();}
};
}

bool passwords::put(const QString &what,const QString &label,const QByteArray &secret){
 Talk t;
 if(!t.begin()||!t.unlock(QDBusObjectPath(collection)))return false;
 const QVariantMap about{{api+"Item.Label",label},{api+"Item.Attributes",QVariant::fromValue(Words{{"application","com.goreecloud.commander"},{"purpose",what}})}};
 const auto r=t.call(collection,"Collection","CreateItem",{about,QVariant::fromValue(Secret{t.session,{},secret,"text/plain"}),true});
 return r.size()==2&&t.answered(r[1].value<QDBusObjectPath>())&&get(what)==secret;
}
QByteArray passwords::get(const QString &what){
 Talk t;
 if(!t.begin())return {};
 for(const auto &item:t.find(what)){
  if(!t.unlock(item))continue;
  const auto r=t.call(item.path(),"Item","GetSecret",{QVariant::fromValue(t.session)});
  if(r.size()==1)return qdbus_cast<Secret>(r[0]).value;
 }
 return {};
}
bool passwords::drop(const QString &what){
 Talk t;
 if(!t.begin())return false;
 for(const auto &item:t.find(what)){
  const auto r=t.call(item.path(),"Item","Delete",{});
  if(r.size()!=1||!t.answered(r[0].value<QDBusObjectPath>()))return false;
 }
 return t.find(what).isEmpty();
}
#include "passwords.moc"
