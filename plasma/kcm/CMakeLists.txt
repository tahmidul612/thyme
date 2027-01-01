# kcm_thyme: Thyme's page in System Settings. Build it on its own:
#   cmake -S plasma/kcm -B plasma/build/kcm -DCMAKE_BUILD_TYPE=Release
#   cmake --build plasma/build/kcm
# For a package add -DCMAKE_INSTALL_PREFIX=/usr and run `cmake --install`.
cmake_minimum_required(VERSION 3.22)
project(kcm_thyme LANGUAGES CXX)

set(CMAKE_CXX_STANDARD 20)
set(CMAKE_CXX_STANDARD_REQUIRED ON)

find_package(ECM 6.0 REQUIRED NO_MODULE)
list(APPEND CMAKE_MODULE_PATH ${ECM_MODULE_PATH})
include(KDEInstallDirs)
include(KDECMakeSettings)
include(KDECompilerSettings NO_POLICY_SCOPE)

find_package(Qt6 6.6 REQUIRED COMPONENTS Core DBus Gui Qml Quick)
find_package(KF6 6.0 REQUIRED COMPONENTS CoreAddons I18n KCMUtils)

add_definitions(-DTRANSLATION_DOMAIN="kcm_thyme")

kcmutils_add_qml_kcm(kcm_thyme SOURCES thymesettings.cpp thymesettings.h)
target_link_libraries(kcm_thyme PRIVATE
    Qt::DBus Qt::Gui Qt::Quick KF6::CoreAddons KF6::I18n KF6::KCMUtilsQuick)

if(BUILD_TESTING)
    find_package(Qt6 REQUIRED COMPONENTS Test Widgets)
    add_executable(kcm_thyme_test tests/kcmtest.cpp)
    target_link_libraries(kcm_thyme_test PRIVATE
        Qt::DBus Qt::Quick Qt::Test Qt::Widgets KF6::CoreAddons KF6::KCMUtilsQuick)
    add_dependencies(kcm_thyme_test kcm_thyme)
endif()
