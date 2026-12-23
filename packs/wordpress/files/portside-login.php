<?php
/**
 * Plugin Name: Portside admin login
 * Description: One-click admin login from the Portside app, for local development only.
 *
 * Added by Portside's WordPress Pack. It does nothing outside DDEV, and each
 * login link works once and expires after two minutes. Safe to delete: Portside
 * adds it again the next time you use one-click login.
 */

if ( getenv( 'IS_DDEV_PROJECT' ) !== 'true' ) {
	return;
}

add_action(
	'init',
	static function () {
		if ( ! isset( $_GET['portside-login'] ) || ! is_string( $_GET['portside-login'] ) ) {
			return;
		}
		$token = $_GET['portside-login'];
		if ( ! preg_match( '/^[a-f0-9]{64}$/', $token ) ) {
			return;
		}
		$key   = 'portside_login_' . hash( 'sha256', $token );
		$login = get_transient( $key );
		delete_transient( $key );
		$user = is_string( $login ) && '' !== $login ? get_user_by( 'login', $login ) : false;
		if ( ! $user ) {
			wp_die( 'This login link has expired. Click Admin in Portside again.', 'Login link expired', array( 'response' => 403 ) );
		}
		wp_set_current_user( $user->ID );
		wp_set_auth_cookie( $user->ID, false, is_ssl() );
		wp_safe_redirect( admin_url() );
		exit;
	}
);
