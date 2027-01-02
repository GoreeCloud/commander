#include "notes.h"
#include "owner.h"
#include <QCryptographicHash>
#include <QDBusConnection>
#include <QDBusMessage>
#include <QDir>
#include <QFileInfo>
#include <QProcess>
#include <QSettings>

QStringList Notes::kinds(){return {"starts","ended","refused","soon","link"};}

Notes::Notes(Owner *owner,QObject *parent):QObject(parent),m_owner(owner){
 const QSettings kept;
 for(const auto &k:kinds())m_on[k]=kept.value("Notifications/"+k,k!="ended").toBool();
 desktop=[](const QString &title,const QString &body,bool urgent){
  auto m=QDBusMessage::createMethodCall("org.freedesktop.Notifications","/org/freedesktop/Notifications","org.freedesktop.Notifications","Notify");
  m.setArguments({QString("Commander"),uint(0),QString("com.goreecloud.commander"),title,body,QStringList(),QVariantMap{{"desktop-entry","com.goreecloud.commander"},{"urgency",QVariant::fromValue(uchar(urgent?2:1))}},-1});
  QDBusConnection::sessionBus().send(m);
 };
 sender=[this](const QStringList &words,std::function<void(int)> done){
  auto *run=new QProcess(this);
  run->setStandardOutputFile(QProcess::nullDevice());run->setStandardErrorFile(QProcess::nullDevice());
  connect(run,&QProcess::errorOccurred,this,[run,done](QProcess::ProcessError e){if(e==QProcess::FailedToStart){done(-1);run->deleteLater();}});
  connect(run,&QProcess::finished,this,[run,done](int code,QProcess::ExitStatus how){done(how==QProcess::NormalExit?code:-1);run->deleteLater();});
  run->start(m_program,words);
 };
 connect(owner,&Owner::changed,this,&Notes::look);
 connect(owner,&Owner::receiptsChanged,this,&Notes::look);
 connect(owner,&Owner::linkChanged,this,&Notes::look);
}
void Notes::lookForSender(const QString &program){
 m_program=QFileInfo(program).isExecutable()?program:QString();
 m_others=m_program.isEmpty()?"none":QSettings().value("Notifications/others",false).toBool()?"on":"off";
 emit changed();
}
void Notes::choose(const QString &kind,bool on){
 if(!kinds().contains(kind))return;
 m_on[kind]=on;QSettings().setValue("Notifications/"+kind,on);emit changed();
}
void Notes::connectOthers(){
 if(m_others!="off")return;
 m_others="asking";m_trouble.clear();emit changed();
 // A real message is the only proof that this computer may send to this topic.
 sender({"send","--topic","servers/commander","--title","Commander can send to this device","--body","You connected it in Commander's settings."},[this](int code){
  m_others=code==0?"on":"off";
  m_trouble=code==0?QString():code==75?QString("Notify can’t be reached right now. The test message waits. Try again later."):QString("Notify did not take the test message. This computer may not send to the topic “servers/commander” yet.");
  QSettings().setValue("Notifications/others",code==0);emit changed();
 });
}
void Notes::disconnectOthers(){
 if(m_others!="on")return;
 m_others="off";QSettings().setValue("Notifications/others",false);emit changed();
}
Notes::Seen Notes::now() const{
 Seen s;
 for(const auto &r:m_owner->running())s.running<<r.toMap()["name"].toString();
 for(const auto &r:m_owner->ended())if(r.toMap()["by"].toString().size()&&r.toMap()["state"]!="discarded")s.ended<<r.toMap()["name"].toString();
 for(const auto &r:m_owner->receipts())s.refused+=r.toMap()["refused"].toBool();
 s.link=m_owner->link();s.receipts=m_owner->receiptState();
 return s;
}
void Notes::start(){m_seen=now();m_seen.link="up";m_seen.receipts="intact";m_started=true;look();}
void Notes::tell(const QString &kind,const QString &title,const QString &body,bool urgent){
 if(kind!="receipts"&&!m_on[kind].toBool())return;
 desktop(title,body,urgent);
 if(m_others=="on")sender({"send","--topic","servers/commander","--title",title,"--body",body,"--level",urgent?"critical":kind=="link"?"warning":"info"},[](int){});
}
void Notes::look(){
 if(!m_started)return;
 const Seen s=now(),before=m_seen;m_seen=s;
 if(!(s.running-before.running).isEmpty())tell("starts","A command has started","Open Commander to see it or to stop it.");
 if(!(s.ended-before.ended).isEmpty())tell("ended","A command has ended","Its receipt says what came of it.");
 if(s.refused>before.refused)tell("refused","Something was refused","The receipts show what was asked for.");
 if(s.link=="down"&&before.link!="down")tell("link","The link to Mesh has stopped","Nobody can ask for anything until it works again.");
 if(s.receipts=="broken"&&before.receipts!="broken")tell("receipts","The receipts can’t be trusted","If you did not do this, stop everything and look into it.",true);
 // Once for each permission and end date, also after a new start.
 QSettings kept;QStringList told=kept.value("Notifications/told").toStringList(),still;bool soon=false;
 for(const auto &p:m_owner->permissions()){
  const auto m=p.toMap();
  const QString mark=QCryptographicHash::hash((m["key"].toString()+m["untilLong"].toString()).toUtf8(),QCryptographicHash::Sha256).toHex().left(16);
  if(!m["soon"].toBool())continue;
  if(!told.contains(mark))soon=true;
  still<<mark;
 }
 if(still!=told&&m_on["soon"].toBool())kept.setValue("Notifications/told",still);
 if(soon)tell("soon","A permission ends soon","It ends by itself within 3 days. Commander shows which one.");
}
