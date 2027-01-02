#include "ai.h"
#include "passwords.h"
#include <QNetworkReply>
#include <QNetworkRequest>
#include <QPointer>
#include <QSettings>
#include <QThread>

Ai::Ai(QObject *parent):QObject(parent){
 const QSettings kept;
 m_address=goodAddress(kept.value("AI/address").toString()).toString();
 m_server=!m_address.isEmpty()&&kept.value("AI/server",false).toBool();
 m_router=kept.value("AI/router",false).toBool();
 const QString use=kept.value("AI/use").toString();
 m_use=(use=="server"&&m_server)||(use=="router"&&m_router)?use:"none";
 const auto away=[this](auto work,auto done){
  auto *t=QThread::create([self=QPointer<Ai>(this),work,done]{
   const auto result=work();
   QMetaObject::invokeMethod(self,[done,result]{done(result);},Qt::QueuedConnection);
  });
  connect(t,&QThread::finished,t,&QObject::deleteLater);t->start();
 };
 const auto label=[](const QString &which){return which=="server"?QString("GoreeCloud AI — Access token — Commander"):QString("OpenRouter — API key — Commander");};
 store.put=[away,label](QString which,QByteArray secret,std::function<void(bool)> done){away([=]{return passwords::put(which,label(which),secret);},done);};
 store.get=[away](QString which,std::function<void(QByteArray)> done){away([=]{return passwords::get(which);},done);};
 store.drop=[away](QString which,std::function<void(bool)> done){away([=]{return passwords::drop(which);},done);};
 ask=[this](const QUrl &url,const QByteArray &secret,std::function<void(int)> done){
  QNetworkRequest r(url);
  r.setRawHeader("Authorization","Bearer "+secret);
  // The secret goes to this address only. Another one that the answer names is not followed.
  r.setAttribute(QNetworkRequest::RedirectPolicyAttribute,QNetworkRequest::ManualRedirectPolicy);
  r.setAttribute(QNetworkRequest::CookieLoadControlAttribute,QNetworkRequest::Manual);
  r.setAttribute(QNetworkRequest::CookieSaveControlAttribute,QNetworkRequest::Manual);
  r.setTransferTimeout(15000);
  auto *reply=m_net.get(r);
  connect(reply,&QNetworkReply::finished,this,[reply,done]{const int code=reply->attribute(QNetworkRequest::HttpStatusCodeAttribute).toInt();reply->deleteLater();done(code);});
 };
}
void Ai::say(const QString &text,bool good){m_notice=text;m_good=good;m_busy=false;emit changed();}
QUrl Ai::goodAddress(const QString &text){
 QUrl url(text.trimmed(),QUrl::StrictMode);
 const QString host=url.host();
 const bool here=host=="localhost"||host=="127.0.0.1"||host=="::1";
 // Between two computers, a connection is always encrypted.
 if(!url.isValid()||host.isEmpty()||!(url.scheme()=="https"||(here&&url.scheme()=="http"))||!url.userInfo().isEmpty()||url.hasQuery()||url.hasFragment())return {};
 while(url.path().endsWith('/'))url.setPath(url.path().chopped(1));
 return url;
}
void Ai::choose(const QString &which){
 if(which!="none"&&!(which=="server"&&m_server)&&!(which=="router"&&m_router))return;
 m_use=which;QSettings().setValue("AI/use",which);emit changed();
}
void Ai::testAndSave(const QString &which,const QString &address,const QString &text){
 if(m_busy||(which!="server"&&which!="router"))return;
 const QByteArray secret=text.trimmed().toUtf8();
 QUrl url("https://openrouter.ai/api/v1/key");
 if(which=="server"){
  const QUrl base=goodAddress(address);
  if(base.isEmpty()){say("That address can’t be used. It starts with https:// and has no name or password in it.");return;}
  url=base;url.setPath(base.path()+"/v1/models");
 }
 for(const char c:secret)if(c<0x21||c>0x7e){say("That does not look like a token or a key.");return;}
 const bool saved=which=="server"?m_server:m_router;
 if(secret.isEmpty()&&!saved){say(which=="server"?"Enter the access token of your server.":"Enter your OpenRouter key.");return;}
 // A saved token belongs to the address it was saved for, and never goes to another one.
 if(secret.isEmpty()&&which=="server"&&goodAddress(address).toString()!=m_address){say("Enter the access token again. The saved one belongs to the old address.");return;}
 m_busy=true;m_notice.clear();emit changed();
 if(!secret.isEmpty()){test(which,url,secret,true);return;}
 store.get(which,[this,which,url](QByteArray kept){
  if(kept.isEmpty())say("Your computer’s password store did not give it out. Enter it again.");else test(which,url,kept,false);
 });
}
void Ai::test(const QString &which,const QUrl &url,const QByteArray &secret,bool save){
 const QString name=which=="server"?"Your server":"OpenRouter";
 ask(url,secret,[this,which,url,secret,save,name](int code){
  const QString rest=save?" Nothing was saved.":" What is saved stays as it is.";
  if(code==401||code==403){say(name+" does not accept it."+rest);return;}
  if(code!=200){say((code?name+QString(" answered with code %1.").arg(code):name+" did not answer.")+rest);return;}
  if(!save){say(name+" accepts it. It still works.",true);return;}
  store.put(which,secret,[this,which,url,name](bool done){
   if(!done){say("It works, but your computer’s password store did not keep it. Nothing was saved.");return;}
   QSettings kept;
   if(which=="server"){QUrl base=url;base.setPath(url.path().chopped(int(qstrlen("/v1/models"))));m_address=base.toString();m_server=true;kept.setValue("AI/address",m_address);kept.setValue("AI/server",true);}
   else{m_router=true;kept.setValue("AI/router",true);}
   say(name+" accepts it, and it is saved.",true);
  });
 });
}
void Ai::remove(const QString &which){
 if(m_busy||(which!="server"&&which!="router"))return;
 m_busy=true;m_notice.clear();emit changed();
 store.drop(which,[this,which](bool done){
  if(!done){say("Your computer’s password store did not remove it. Nothing has changed.");return;}
  QSettings kept;
  if(which=="server"){m_server=false;m_address.clear();kept.remove("AI/address");kept.remove("AI/server");}else{m_router=false;kept.remove("AI/router");}
  if(m_use==which){m_use="none";kept.setValue("AI/use","none");}
  say("It is removed from this computer.",true);
 });
}
