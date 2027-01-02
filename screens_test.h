#pragma once
// Opens the real window on a made-up computer, uses it, and saves a picture of every page.
#include "fixture.h"
#include <QDebug>
#include <QImage>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include <QQuickItem>
#include <QQuickWindow>
#include <QSettings>
#include <QStandardPaths>
#include <QTemporaryDir>
#include <QTest>

// The approved drawing: tile, second computer, its screen and the pointer, on its own 108 by 108 grid.
static bool iconDrawn(int size){
 const QImage image=QGuiApplication::windowIcon().pixmap(size,size).toImage();
 if(image.isNull()||image.width()<size)return false;
 const auto at=[&](double x,double y){return image.pixelColor(int(x*image.width()/108),int(y*image.height()/108)).name();};
 return at(20,25)=="#0e4a54"&&at(40,30)=="#f4fbfa"&&at(48,30)=="#0b3840"&&at(66.7,34.3)=="#ffc04d"&&image.pixelColor(0,0).alpha()==0;
}
static int iconTest(){
 const bool named=QGuiApplication::desktopFileName()=="com.goreecloud.commander";
 const bool small=iconDrawn(48),large=iconDrawn(256);
 qInfo()<<"desktop name, icon at 48 and 256"<<named<<small<<large;
 return named&&small&&large?0:30;
}

static QStringList screenFaults;
static void onMessage(QtMsgType type,const QMessageLogContext&,const QString &text){
 if(type!=QtDebugMsg&&type!=QtInfoMsg&&!text.contains("propagateSizeHints")&&!text.contains("does not support"))screenFaults<<text;
 fprintf(stderr,"%s\n",qPrintable(text));
}
static QQuickItem *named(QQuickItem *in,const QString &name){
 if(in->objectName()==name&&in->isVisible())return in;
 for(auto *c:in->childItems())if(auto *f=named(c,name))return f;
 return nullptr;
}
static bool press(QQuickWindow *w,const QString &name){
 auto *item=named(w->contentItem(),name);
 if(!item||!item->isEnabled())return false;
 QTest::qWait(80);item->forceActiveFocus(Qt::TabFocusReason);QTest::keyClick(w,Qt::Key_Space);QTest::qWait(60);
 return true;
}
static void go(QQuickWindow *w,const QString &name){QTest::qWait(120);if(!press(w,name))screenFaults<<"could not press "+name;}
// Text that is drawn outside the window, or cut off without dots, is a fault.
static void outside(QQuickItem *item,QQuickWindow *w,const QString &page,bool clipped=false){
 if(!item->isVisible()||item->opacity()==0)return;
 clipped=clipped||item->clip();
 if(QByteArray(item->metaObject()->className()).startsWith("Words")&&!item->property("text").toString().isEmpty()){
  if(item->property("color").value<QColor>()==QColor(Qt::black))screenFaults<<page+": text without a color of its own: "+item->property("text").toString();
  const QRectF r=item->mapRectToScene(QRectF(0,0,item->width(),item->height()));
  if(r.left()<-1||r.right()>w->width()+1||(!clipped&&r.bottom()>w->height()+1))screenFaults<<page+": outside the window: "+item->property("text").toString();
  if(item->property("elide").toInt()==Qt::ElideNone&&item->property("wrapMode").toInt()==0&&item->parentItem()&&item->property("contentWidth").toReal()>item->width()+1)screenFaults<<page+": cut off: "+item->property("text").toString();
 }
 for(auto *c:item->childItems())outside(c,w,page,clipped);
}
static int screensTest(const QString &folder){
 qputenv("TZ","America/Chicago");tzset();
 QStandardPaths::setTestModeEnabled(true);
 QTemporaryDir settings;QSettings::setPath(QSettings::NativeFormat,QSettings::UserScope,settings.path());
 qInstallMessageHandler(onMessage);
 QDir().mkpath(folder);
 const auto need=[](bool good,const char *what){if(!good)screenFaults<<QString("not as it should be: ")+what;};
 const auto with=[&](const QString &root,bool empty,const std::function<void(Owner&,QQuickWindow*,QObject*,std::function<void(const char*)>)> &use){
  Owner owner(fixture::computer(root,empty));owner.setNow(fixture::now());owner.setLink(empty?"none":"up");owner.refresh();
  QQmlApplicationEngine engine;engine.rootContext()->setContextProperty("owner",&owner);
  engine.loadFromModule("GoreeCloud.Commander","Main");
  if(engine.rootObjects().isEmpty()){screenFaults<<"the window did not open";return;}
  auto *w=qobject_cast<QQuickWindow*>(engine.rootObjects().first());
  auto *look=engine.singletonInstance<QObject*>("GoreeCloud.Commander","Look");
  if(!w||!look){screenFaults<<"no window or no look";return;}
  look->setProperty("dark",false);look->setProperty("still",true);
  const auto shot=[&,w](const char *name){QTest::qWait(150);outside(w->contentItem(),w,name);if(!w->grabWindow().save(folder+'/'+name+".png"))screenFaults<<QString("no picture of ")+name;};
  use(owner,w,look,shot);
 };
 QTemporaryDir one,two,three;
 with(one.path(),false,[&](Owner &owner,QQuickWindow *w,QObject *look,auto shot){
  need(look->property("covered").toBool(),"details start covered");
  shot("access-covered");
  QMetaObject::invokeMethod(look,"choose",Q_ARG(QVariant,"session"));shot("access");
  look->setProperty("dark",true);shot("access-dark");look->setProperty("dark",false);
  need(press(w,"endAsk"),"end can be asked for by keyboard");shot("ending");
  need(owner.permissions().size()==8,"asking alone ends nothing");
  go(w,"go-run");shot("running");look->setProperty("dark",true);shot("running-dark");look->setProperty("dark",false);
  go(w,"go-receipts");shot("receipts");look->setProperty("dark",true);shot("receipts-dark");look->setProperty("dark",false);
  go(w,"go-settings");shot("settings");
  need(press(w,"shots-cover")&&look->property("covered").toBool(),"covering works at once");shot("settings-covered");
  go(w,"go-run");shot("running-covered");
  QMetaObject::invokeMethod(look,"choose",Q_ARG(QVariant,"session"));
  go(w,"go-access");owner.setLink("down");shot("link-down");owner.setLink("up");
  w->resize(420,800);shot("small-access");need(press(w,"row-home-server"),"a permission opens in a small window");shot("small-detail");need(press(w,"back"),"and closes there");go(w,"go-run");shot("small-running");go(w,"go-receipts");shot("small-receipts");go(w,"go-settings");shot("small-settings");w->resize(1280,800);
  w->resize(900,640);go(w,"go-access");shot("middle-access");need(press(w,"row-approval-trial"),"a permission opens");shot("middle-detail");need(press(w,"back"),"and closes");go(w,"go-receipts");shot("middle-receipts");w->resize(1280,800);
  go(w,"go-run");need(press(w,"stopOne")&&owner.running()[0].toMap()["stopping"].toBool(),"stopping one command");shot("stopping");
  go(w,"go-access");press(w,"endAsk");need(press(w,"endNow")&&owner.permissions().size()==7,"ending one permission");shot("one-less");
  need(press(w,"stopAll")&&owner.stopped(),"stopping everything");shot("stopped");
  w->resize(420,800);shot("small-stopped");w->resize(1280,800);
  owner.authorize=[](std::function<void(bool)> done){done(false);};press(w,"turnOn");need(owner.stopped(),"no password, no access");shot("still-stopped");
  owner.authorize=[](std::function<void(bool)> done){done(true);};press(w,"turnOn");need(!owner.stopped(),"access is on again");
 });
 with(two.path(),true,[&](Owner&,QQuickWindow*,QObject*,auto shot){shot("empty");});
 // A new start forgets what was only for one session.
 with(three.path(),false,[&](Owner &owner,QQuickWindow *w,QObject *look,auto shot){
  need(look->property("covered").toBool(),"covered again after a new start");
  QMetaObject::invokeMethod(look,"choose",Q_ARG(QVariant,"always"));
  const QString f=three.path()+"/state/receipts-ask.jsonl";fixture::write(f,fixture::read(f).left(60));owner.refresh();go(w,"go-receipts");shot("receipts-broken");
  need(owner.receiptState()=="broken","a cut log is seen");
 });
 screenFaults.removeDuplicates();
 for(const auto &f:std::as_const(screenFaults))fprintf(stderr,"FAULT %s\n",qPrintable(f));
 fprintf(stderr,"%lld faults\n",(long long)screenFaults.size());
 return screenFaults.isEmpty()?0:40;
}
