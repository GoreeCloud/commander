#include <QByteArray>
#include <QGuiApplication>
#include <QIcon>
#include <QQmlApplicationEngine>
#include <QQmlContext>
#include "ai.h"
#include "notes.h"
#include "owner.h"
#include <QDir>
#include <QSysInfo>
static QVariantMap about(){
 return {{"version",COMMANDER_VERSION},{"revision",COMMANDER_REVISION},{"date",COMMANDER_DATE},{"qt",qVersion()},{"system",QString("Qt %1, %2, %3").arg(qVersion(),QSysInfo::prettyProductName(),QSysInfo::currentCpuArchitecture())}};
}
#ifdef COMMANDER_TEST_BUILD
#include "screens_test.h"
#endif
int main(int argc,char **argv){
#ifndef COMMANDER_TEST_BUILD
 // Only the test build has these. The installed app must not take anything for a switch.
 for(int i=1;i<argc;++i){const QByteArray arg(argv[i]);if(arg=="--screens-test"||arg=="--icon-test")return 64;}
#endif
 QGuiApplication app(argc,argv);
 app.setApplicationName("GoreeCloud Commander");app.setOrganizationName("GoreeCloud");
 // The desktop finds the menu entry and its icon by this name.
 app.setDesktopFileName("com.goreecloud.commander");
 app.setWindowIcon(QIcon(":/commander/com.goreecloud.commander.svg"));
#ifdef COMMANDER_TEST_BUILD
 if(app.arguments().contains("--icon-test"))return iconTest();
 if(app.arguments().contains("--screens-test"))return screensTest(app.arguments().last());
#endif
 Owner owner(Owner::usual());
 Notes notes(&owner);Ai ai;
 notes.lookForSender(QDir::homePath()+"/.local/bin/gc-notify");
 owner.refresh();
 QQmlApplicationEngine engine;
 engine.rootContext()->setContextProperty("owner",&owner);
 engine.rootContext()->setContextProperty("notes",&notes);
 engine.rootContext()->setContextProperty("ai",&ai);
 engine.rootContext()->setContextProperty("about",about());
 engine.loadFromModule("GoreeCloud.Commander","Main");
 if(engine.rootObjects().isEmpty())return 2;
 owner.watch();notes.start();
 return app.exec();
}
