package com.cca.remote.model

import com.cca.remote.kit.Attachment
import com.cca.remote.kit.HostLauncher
import com.cca.remote.kit.LaunchAccount
import com.cca.remote.kit.LaunchResult
import com.cca.remote.kit.LaunchTemplate
import com.cca.remote.kit.Listener
import com.cca.remote.kit.ManageOp
import com.cca.remote.kit.ManageResult
import com.cca.remote.kit.PairInvite
import com.cca.remote.kit.PairStep
import com.cca.remote.kit.Peer
import com.cca.remote.kit.PeerListing
import com.cca.remote.kit.ProjectsResult
import com.cca.remote.kit.RemoteClient
import com.cca.remote.kit.RemoteSession
import com.cca.remote.kit.RemoteStore
import com.cca.remote.kit.RenameResult
import com.cca.remote.kit.ScheduleAsk
import com.cca.remote.kit.ScheduleReply
import com.cca.remote.kit.SerialQueue
import com.cca.remote.kit.ServerPaths
import com.cca.remote.kit.ServerRef
import com.cca.remote.kit.ShareReply
import com.cca.remote.kit.SwarmReply

/**
 * 界面背后的那一头（ios/App/Model/Backend.swift）：真的（kit 的 RemoteClient，连服务器）或者演示（DemoBackend，不联网）。
 * 除了 peers、shares、deviceName、link 都是阻塞的（联网、算密钥、等那台电脑回话）：AppModel 在 Dispatchers.IO 上调；link 只是建好，start 以后在后台接
 */
interface Backend {
    val isDemo: Boolean

    /** 配对时告诉电脑这台手机叫什么（改了只影响以后的配对） */
    var deviceName: String

    fun peers(): List<Peer>

    /** 别人只共享给这台手机看的会话（kit 的 RemoteClient.shares：一个会话一项，不算配对的电脑；测试里假的没有） */
    fun shares(): List<Peer> = emptyList()

    /** 配对的电脑和它们上面的会话，再是共享来的会话 */
    fun list(): List<PeerListing>

    /** 没成是 kit 的 RemoteFailure（code 是原因） */
    fun pair(invite: PairInvite, progress: (PairStep) -> Unit): Peer

    fun unpair(peer: Peer): Boolean

    /** 这台手机在这台服务器上的指纹（电脑那头 cca remote peers 看得到同一个） */
    fun fingerprint(server: ServerRef): String?

    /** 这台手机到这台服务器现在怎么走（kit 的 RemoteClient.paths：有哪些入口、现在经哪个；演示的、测试里假的直接连着）。头一次要读密钥库 */
    fun paths(server: ServerRef): ServerPaths = ServerPaths()

    /** 接入一个会话（终端那一页头一次排好版时）：会话说了只让看的照只看接 */
    fun link(peer: Peer, session: RemoteSession, cols: Int, rows: Int, readOnly: Boolean, fresh: Boolean): TerminalLink

    /**
     * 请那台电脑的启动器照模板起一个会话（远程启动）：account 是挑的账号（那台电脑的 cca 让挑时；旧版的给 null，用模板自己定的），dir 是选的项目
     * （projects 列的一个；模板写了文件夹的给 null），cols、rows 是新会话的大小，line 是开场白（模板能带的才给），review：这个会话打开并行评审
     * （说明里说能打开的才给），grant：风控冲突确认后带回的授权。起来了是新会话的编号
     */
    fun launch(
        peer: Peer,
        launcher: HostLauncher,
        template: LaunchTemplate,
        account: LaunchAccount?,
        dir: String?,
        cols: Int,
        rows: Int,
        line: String?,
        review: Boolean,
        grant: String?,
    ): LaunchResult

    /** 问那台电脑起会话时能选哪些项目（:kit 的 Projects.kt，RemoteClient.projects）：没写文件夹的模板用 */
    fun projects(peer: Peer, launcher: HostLauncher): ProjectsResult

    /**
     * 续接以前的一个会话（:kit 的 RemoteClient.resume）：请那台电脑的启动器接着它再起一次。session：它的编号（HostResume.id）；account：换成哪个账号
     * （AccountStatus.id），null 是它原来的
     */
    fun resume(peer: Peer, launcher: HostLauncher, session: String, account: String?, cols: Int, rows: Int, review: Boolean, grant: String?): LaunchResult

    /** 请那台电脑做一样（远程管理：刷新用量、改别名……）：在电脑上运行 cca 的同一条命令，回它做没做、为什么 */
    fun manage(peer: Peer, launcher: HostLauncher, op: ManageOp): ManageResult

    /** 多账号协作的看板、判别器的偏好表（远程管理的 swarm_board、swarm_route）：启动器自己答，回的是数据 */
    fun swarm(peer: Peer, launcher: HostLauncher, op: ManageOp): SwarmReply

    /** 会话共享（kit 的 Share.kt，RemoteClient.sharing）：请那台电脑共享、停止共享，问它共享给了谁 */
    fun sharing(peer: Peer, launcher: HostLauncher, op: ManageOp): ShareReply

    /** 定时任务（kit 的 Schedule.kt，RemoteClient.schedule）：问它有哪些、哪一次做得怎么样，请它加、改、运行、合并 */
    fun schedule(peer: Peer, launcher: HostLauncher, ask: ScheduleAsk): ScheduleReply

    /**
     * 给会话起别名（列表里长按的「重命名…」）：经服务器接上它那台电脑上的宿主说一句（不接进会话），宿主改好了回清理过的别名。
     * 空的是去掉别名
     */
    fun rename(peer: Peer, session: RemoteSession, alias: String): RenameResult

    /** 直推（Pusher）用的那一头：真的才有（演示的不联网） */
    val push: PushLink? get() = null
}

class LiveBackend(store: RemoteStore, deviceName: String) : Backend {
    val client = RemoteClient(store, deviceName)

    override val isDemo: Boolean get() = false

    override var deviceName: String
        get() = client.deviceName
        set(v) {
            client.deviceName = v
        }

    override fun peers(): List<Peer> = client.peers()

    override fun shares(): List<Peer> = client.shares()

    override fun list(): List<PeerListing> = client.list()

    override fun pair(invite: PairInvite, progress: (PairStep) -> Unit): Peer = client.pair(invite, progress)

    override fun unpair(peer: Peer): Boolean = client.unpair(peer)

    override fun fingerprint(server: ServerRef): String? = client.fingerprint(server)

    override fun paths(server: ServerRef): ServerPaths = client.paths(server)

    override fun link(peer: Peer, session: RemoteSession, cols: Int, rows: Int, readOnly: Boolean, fresh: Boolean): TerminalLink =
        AttachmentLink(Attachment(client, peer, session.sid, cols, rows, readOnly || session.info.viewOnly, fresh))

    override fun launch(
        peer: Peer,
        launcher: HostLauncher,
        template: LaunchTemplate,
        account: LaunchAccount?,
        dir: String?,
        cols: Int,
        rows: Int,
        line: String?,
        review: Boolean,
        grant: String?,
    ): LaunchResult = client.launch(peer, launcher.sid, template, cols, rows, line, account?.id, dir, review, grant)

    override fun projects(peer: Peer, launcher: HostLauncher): ProjectsResult = client.projects(peer, launcher.sid)

    override fun resume(
        peer: Peer,
        launcher: HostLauncher,
        session: String,
        account: String?,
        cols: Int,
        rows: Int,
        review: Boolean,
        grant: String?,
    ): LaunchResult = client.resume(peer, launcher.sid, session, cols, rows, account, review, grant)

    override fun manage(peer: Peer, launcher: HostLauncher, op: ManageOp): ManageResult = client.manage(peer, launcher.sid, op)

    override fun swarm(peer: Peer, launcher: HostLauncher, op: ManageOp): SwarmReply = client.swarm(peer, launcher.sid, op)

    override fun sharing(peer: Peer, launcher: HostLauncher, op: ManageOp): ShareReply = client.sharing(peer, launcher.sid, op)

    override fun schedule(peer: Peer, launcher: HostLauncher, ask: ScheduleAsk): ScheduleReply = client.schedule(peer, launcher.sid, ask)

    override fun rename(peer: Peer, session: RemoteSession, alias: String): RenameResult = client.rename(peer, session.sid, alias)

    /** 收通知的连接（kit 的 Listener）的事件都在这一个队列上出来 */
    private val listenQueue = SerialQueue("cca.listen")

    override val push: PushLink =
        object : PushLink {
            override fun servers(): List<ServerRef> = client.servers()

            override fun noteKeys() = client.noteKeys()

            override fun register(server: ServerRef, sids: List<String>?, usage: Boolean?) = client.pushDirect(server, sids, usage)

            /** 和推送服务的拿掉一样：令牌、环境都是空的 */
            override fun unregister(server: ServerRef) = client.pushSet(server, "", "")

            override fun listen(server: ServerRef, events: Listener.Events): NoteStream = ListenerStream(client.listen(server, listenQueue, events))
        }
}

/** kit 的 Listener 当 NoteStream 用 */
private class ListenerStream(private val l: Listener) : NoteStream {
    override val heard: Double get() = l.heard

    override val ping: Double get() = l.ping

    override fun start() = l.start()

    override fun ack(ids: List<String>) = l.ack(ids)

    override fun nudge() = l.nudge()

    override fun close() = l.close()
}
